import { hashNumber, hashText, mix, Reader, Writer } from './bytes.mjs';
import { putCell, putSums, quantised, takeCell, takeSums } from './cells.mjs';
import { ACT, ASK, HOLD, Link, NEW, REST, SHAPE } from './link.mjs';
import { compile, fingerprint, settle, TEXT, THING } from './schema.mjs';
import { Track } from './track.mjs';

const REST_TICKS = 45;
const GRANT_TICKS = 40;
const STILL_TICKS = 12;
const TOMB_TICKS = 3600;
const OWN_COUNT_TICKS = 600;
const COUNT_TICKS = 3600;
const RECENT_TICKS = 120;
const BUCKETS = 256;
const PER = 2147483648;
const LAW_GRAIN = 0.25;
const NEAR_M = 12;
const APART_M = 400;
const FULL = 1;
const EXTRAS = 2;
const REMOVED = 4;
const ROUGH = 1;
const AGED = 2;
const COUNTED = 4;
const LAWFUL = 8;
export const NOTE_DIGEST = 1;
export const NOTE_LISTS = 2;
export const NOTE_TALK = 3;

export const FROM_FILE = 1;
export const FROM_BLOCK = 2;
export const FROM_LINE = 3;

const grown = (Kind, old, size) => {
  const out = new Kind(size);
  if (old) out.set(old);
  return out;
};
const same = (a, b) => a === b || (a !== a && b !== b);

export class Replica {
  constructor(memory, { number, author }) {
    this.memory = memory;
    this.number = number;
    this.maker = author;
    this.props = memory.props().map(compile);
    this.byId = new Map(this.props.map((prop) => [prop.id, prop]));
    this.fingerprint = fingerprint(this.props);
    this.gliders = this.props.filter((prop) => prop.cells.some(quantised));
    this.placed = this.props.find((prop) => prop.name === 'at') ?? null;
    this.playing = this.props.find((prop) => prop.name === 'player') ?? null;
    this.hidden = this.props.filter((prop) => prop.source.secret === true);
    this.makers = new Map();
    this.tellsHost = this.props.some((prop) => prop.source.server === true);
    for (const prop of this.props) {
      const cellsOnly = prop.every.slice();
      cellsOnly[0] &= ~1;
      Object.assign(prop, { cellsOnly, has: null, shadow: null, touched: null, moved: null, texts: new Map(), lists: new Map(), counters: new Map(), sums: new Map(), lawful: null, lawStep: null, lawPaid: null, tracks: new Map(), waits: new Map() });
    }
    this.size = 0;
    this.tick = 0;
    this.shift = 0;
    this.debt = 0;
    this.counter = 0;
    this.countGen = 0;
    this.links = new Set();
    this.up = null;
    this.isHost = true;
    this.here = new Set([number]);
    this.known = new Map();
    this.tombs = new Map();
    this.fileGone = new Set();
    this.waiting = new Map();
    this.fresh = new Set();
    this.held = new Set();
    this.scratch = new Float64Array(Math.max(16, ...this.props.map((prop) => prop.scalars)));
    this.words = new Uint32Array(Math.max(1, ...this.props.map((prop) => prop.words)));
    this.addWords = new Uint32Array(this.words.length);
    this.changes = 0;
    this.births = 0;
    this.yielding = false;
    this.keptChanged = true;
    this.ownMoved = new Set();
    this.quiet = false;
    this.onNote = () => {};
    this.grow(Math.max(1024, memory.rows()));
  }

  grow(rows) {
    if (rows <= this.size) return;
    let size = Math.max(1024, this.size);
    while (size < rows) size *= 2;
    this.size = size;
    this.ida = grown(Uint32Array, this.ida, size);
    this.idn = grown(Uint32Array, this.idn, size);
    this.gen = grown(Uint32Array, this.gen, size);
    this.alive = grown(Uint8Array, this.alive, size);
    this.origin = grown(Uint8Array, this.origin, size);
    this.mine = grown(Uint8Array, this.mine, size);
    this.secret = grown(Uint8Array, this.secret, size);
    this.holder = grown(Uint32Array, this.holder, size);
    this.granted = grown(Float64Array, this.granted, size);
    this.stirred = grown(Float64Array, this.stirred, size);
    this.owner = grown(Uint32Array, this.owner, size);
    this.born = grown(Float64Array, this.born, size);
    for (const prop of this.props) if (prop.has) this.fitProp(prop);
    for (const link of this.links) link.fit(size);
  }

  fitProp(prop) {
    prop.has = grown(Uint8Array, prop.has, this.size);
    prop.shadow = grown(Float64Array, prop.shadow, this.size * prop.scalars);
    prop.touched = grown(Uint32Array, prop.touched, this.size * prop.words);
    prop.moved = grown(Float64Array, prop.moved, this.size);
    if (!prop.lawStep) return;
    const had = prop.lawPaid.length;
    prop.lawStep = grown(Float32Array, prop.lawStep, this.size * prop.scalars);
    prop.lawPaid = grown(Float64Array, prop.lawPaid, this.size * prop.scalars);
    prop.lawPaid.fill(this.debt, had);
  }

  openLaw(prop) {
    if (prop.lawStep) return;
    prop.lawStep = new Float32Array(this.size * prop.scalars);
    prop.lawPaid = new Float64Array(this.size * prop.scalars).fill(this.debt);
    prop.lawful = new Uint8Array(prop.scalars);
  }

  opened(prop) {
    if (prop.has === null) this.fitProp(prop);
    return prop;
  }

  rowOf(a, n) {
    return this.known.get(a)?.get(n) ?? -1;
  }

  rowOfRef(ref) {
    if (ref === 0) return -1;
    const row = this.memory.rowOfRef(ref);
    return row >= 0 && this.alive[row] ? row : -1;
  }

  makeLink(options) {
    return new Link(this, options);
  }

  resume(link) {
    link.known.set(this.alive.map((alive, row) => (alive && link.sees(row) ? 2 : 0)));
  }

  rule() {
    for (let row = 0; row < this.size; row += 1) if (this.holder[row] === this.number || !this.here.has(this.holder[row])) this.holder[row] = 0;
    this.judgeAll();
  }

  blockOf(row) {
    return this.origin[row] === FROM_BLOCK ? this.memory.perOf?.(this.idn[row] - PER) ?? null : null;
  }

  keepOf(row) {
    return this.blockOf(row)?.keep ?? 'player';
  }

  register(row, a, n, origin) {
    this.grow(row + 1);
    if (this.alive[row]) this.unregister(row);
    this.alive[row] = 1;
    this.gen[row] += 1;
    this.births += 1;
    this.born[row] = this.births;
    this.ida[row] = a;
    this.idn[row] = n;
    this.origin[row] = origin;
    this.secret[row] = this.blockOf(row)?.private ? 1 : 0;
    this.holder[row] = 0;
    this.granted[row] = -Infinity;
    this.stirred[row] = this.tick;
    this.owner[row] = 0;
    let made = this.known.get(a);
    if (!made) this.known.set(a, made = new Map());
    made.set(n, row);
    for (const link of this.links) link.forget(row);
    this.judge(row);
    this.meet(row, a, n);
  }

  meet(row, a, n) {
    if (this.waiting.size === 0) return;
    const key = `${a}:${n}`;
    const slots = this.waiting.get(key);
    if (!slots) return;
    this.waiting.delete(key);
    for (const { prop, at, gen, scalar } of slots) {
      const spot = at * prop.scalars + scalar;
      const wait = prop.waits.get(spot);
      if (!this.alive[at] || this.gen[at] !== gen || !prop.has[at] || !wait || (wait.id !== key && !wait.ids?.some((id) => id !== null && `${id.a}:${id.n}` === key))) continue;
      const cell = prop.cells[prop.cellOf[scalar]];
      if (wait.ids) {
        const items = wait.ids.map((id) => this.refHere(id));
        prop.lists.set(spot, items);
        this.memory.storeList(prop.source, at, scalar, items);
        if (wait.ids.every((id, i) => id === null || items[i] !== 0)) prop.waits.delete(spot);
      } else {
        const ref = this.memory.refOf(row);
        prop.waits.delete(spot);
        prop.shadow[spot] = ref;
        this.memory.store(prop.source, at, scalar, 1, [ref]);
        prop.tracks.delete(at);
      }
      this.memory.wrote(prop.id, at);
      const mask = new Uint32Array(prop.words);
      mask[cell.bit >>> 5] |= 1 << (cell.bit & 31);
      if (this.isHost) for (const link of this.links) link.mark(prop, at, mask, false);
    }
  }

  unregister(row) {
    if (!this.alive[row]) return;
    this.alive[row] = 0;
    this.known.get(this.ida[row])?.delete(this.idn[row]);
    this.mine[row] = 0;
    this.held.delete(row);
    this.fresh.delete(row);
    for (const prop of this.props) if (prop.has?.[row]) this.clear(prop, row);
    for (const link of this.links) link.forget(row);
  }

  clear(prop, row) {
    prop.has[row] = 0;
    prop.moved[row] = -Infinity;
    prop.tracks.delete(row);
    const base = row * prop.scalars;
    if (prop.counters.size) for (const cell of prop.cells) prop.counters.delete(base + cell.first);
    if (prop.waits.size) for (let i = 0; i < prop.scalars; i += 1) prop.waits.delete(base + i);
    if (prop.texts.size) for (let i = 0; i < prop.scalars; i += 1) prop.texts.delete(base + i);
    if (prop.lists.size) for (let i = 0; i < prop.scalars; i += 1) prop.lists.delete(base + i);
    prop.touched.fill(0, row * prop.words, (row + 1) * prop.words);
    if (prop.lawStep) prop.lawStep.fill(0, base, base + prop.scalars);
  }

  made(row, origin) {
    if (this.alive[row] && !origin) return;
    if (origin?.file !== undefined) {
      this.register(row, 0, origin.file + 1, FROM_FILE);
      this.fresh.add(row);
    } else if (origin?.per !== undefined) {
      this.register(row, origin.player || this.number, PER + origin.per, FROM_BLOCK);
    } else {
      this.counter += 1;
      this.register(row, this.maker, this.counter, FROM_LINE);
      this.take(row);
    }
  }

  take(row) {
    if (!this.isHost) this.holder[row] = this.number;
    this.mine[row] = 1;
    this.held.add(row);
    this.stirred[row] = this.tick;
  }

  ownerOf(row) {
    return this.owner[row] || (this.origin[row] === FROM_BLOCK ? this.ida[row] : 0);
  }

  makerOf(row) {
    if (!this.alive[row]) return 0;
    return this.ownerOf(row) || (this.ida[row] === this.maker ? this.number : this.makers.get(this.ida[row]) ?? 0);
  }

  busy(row) {
    if (this.alive[row] && this.mine[row]) this.stirred[row] = this.tick;
  }

  judge(row) {
    const owner = this.ownerOf(row);
    let mine;
    if (owner !== 0 && this.here.has(owner)) mine = owner === this.number;
    else if (this.holder[row] !== 0) mine = this.holder[row] === this.number;
    else mine = this.isHost;
    this.mine[row] = mine ? 1 : 0;
  }

  judgeAll() {
    for (let row = 0; row < this.size; row += 1) if (this.alive[row]) this.judge(row);
  }

  owned(row) {
    const owner = this.ownerOf(row);
    return owner !== 0 && this.here.has(owner);
  }

  claim(row) {
    if (row >= this.size || !this.alive[row] || this.mine[row] || this.owned(row)) return;
    if (!this.isHost && this.tick - this.granted[row] < GRANT_TICKS) return;
    if (this.isHost) {
      if (this.tick - this.granted[row] < GRANT_TICKS) return;
      this.holder[row] = 0;
      this.granted[row] = this.tick;
      for (const link of this.links) link.markTop(row, HOLD);
    } else {
      this.holder[row] = this.number;
      this.held.add(row);
      this.up?.markTop(row, HOLD);
    }
    this.mine[row] = 1;
    this.stirred[row] = this.tick;
    for (const prop of this.gliders) if (prop.tracks.has(row)) this.landTrack(prop, row);
  }

  landTrack(prop, row) {
    prop.tracks.delete(row);
    const base = row * prop.scalars;
    this.memory.store(prop.source, row, 0, prop.scalars, prop.shadow.subarray(base, base + prop.scalars));
    this.memory.wrote(prop.id, row);
  }

  rest() {
    for (const row of this.held) {
      if (!this.alive[row]) this.held.delete(row);
      else if (this.tick - this.stirred[row] >= REST_TICKS && (this.up === null || this.up.isIdle(row))) {
        this.held.delete(row);
        if (this.isHost || this.holder[row] !== this.number) continue;
        this.holder[row] = 0;
        this.judge(row);
        if (!this.mine[row]) this.up?.markTop(row, REST);
      }
    }
  }

  added(id, row, scalar, delta) {
    const prop = this.byId.get(id);
    if (!prop || this.quiet) return;
    const key = row * prop.scalars + scalar;
    prop.sums.set(key, (prop.sums.get(key) ?? 0) + delta);
  }

  lawed(id, row, scalar) {
    const prop = this.byId.get(id);
    if (!prop || row >= this.size || !this.alive[row] || !prop.has?.[row]) return;
    this.openLaw(prop);
    const key = row * prop.scalars + scalar;
    let value = this.memory.scalar(prop.source, row, scalar);
    const step = value - prop.shadow[key];
    if (step === step) prop.lawStep[key] = step;
    const due = this.debt - prop.lawPaid[key];
    if (due > LAW_GRAIN || due < -LAW_GRAIN) {
      value = settle(prop.kinds[scalar], value + step * due);
      prop.lawPaid[key] = this.debt;
      this.memory.store(prop.source, row, scalar, 1, [value]);
    }
    prop.shadow[key] = value;
    prop.lawful[scalar] = 1;
    const cell = prop.cells[prop.cellOf[scalar]];
    prop.touched[row * prop.words + (cell.bit >>> 5)] |= 1 << (cell.bit & 31);
  }

  scan() {
    this.memory.drain(this.visit);
    for (const prop of this.props) if (prop.sums.size > 0) prop.sums.clear();
    this.fresh.clear();
  }

  visit = (kind, id, row) => {
    if (kind === 3) {
      if (row >= this.size || !this.alive[row]) this.made(row);
      return;
    }
    if (row >= this.size || !this.alive[row]) {
      if (kind === 4) return;
      this.made(row);
    }
    if (kind === 4) {
      this.lost(row);
      return;
    }
    const prop = this.byId.get(id);
    if (!prop) return;
    if (kind === 1) this.gained(prop, row);
    else if (kind === 2) this.dropped(prop, row);
    else if (!prop.has?.[row]) this.gained(prop, row);
    else this.compare(prop, row);
  };

  lost(row) {
    const [a, n] = [this.ida[row], this.idn[row]];
    if (this.origin[row] === FROM_FILE) this.fileGone.add(n);
    else if (this.origin[row] === FROM_LINE) this.tombs.set(`${a}:${n}`, this.tick);
    if (this.isKept(row)) this.keptChanged = true;
    for (const link of this.links) if (link.mayKnow(row)) link.tellGone(a, n);
    this.unregister(row);
  }

  gained(prop, row) {
    this.opened(prop);
    prop.has[row] = 1;
    this.load(prop, row);
    this.noticeOwner(prop, row);
    if (this.fresh.has(row)) return;
    this.ask(row);
    this.touch(prop, row, prop.every);
    for (const link of this.links) link.mark(prop, row, prop.every, true);
  }

  dropped(prop, row) {
    if (!prop.has?.[row]) return;
    this.clear(prop, row);
    if (prop === this.playing) this.setOwner(row, 0);
    this.words.fill(0);
    this.words[0] = 1;
    this.ask(row);
    this.touch(prop, row, this.words);
    for (const link of this.links) link.mark(prop, row, this.words, true);
  }

  ask(row) {
    if (!this.mine[row]) this.claim(row);
    if (!this.mine[row]) this.up?.markTop(row, ACT);
  }

  touch(prop, row, mask) {
    for (let w = 0; w < prop.words; w += 1) prop.touched[row * prop.words + w] |= mask[w];
    prop.moved[row] = this.tick;
    if (this.mine[row]) this.stirred[row] = this.tick;
    if (this.isKept(row)) this.keptMoved(row);
    this.changes += 1;
  }

  keptMoved(row) {
    if (this.keepOf(row) === 'player') this.keptChanged = true;
    else this.ownMoved.add(row);
  }

  isKept(row) {
    return this.origin[row] === FROM_BLOCK ? this.ida[row] === this.number : this.origin[row] === FROM_LINE && this.owner[row] === this.number && this.owner[row] !== 0;
  }

  noticeOwner(prop, row) {
    if (prop === this.playing && prop.scalars > 0) this.setOwner(row, prop.shadow[row * prop.scalars]);
  }

  setOwner(row, owner) {
    if (this.owner[row] === owner) return;
    this.owner[row] = owner;
    this.judge(row);
    this.keptChanged = true;
    for (const prop of this.hidden) if (prop.has?.[row]) for (const link of this.links) link.mark(prop, row, prop.every, true);
  }

  load(prop, row) {
    const base = row * prop.scalars;
    if (prop.scalars === 0) return;
    if (prop.lawPaid) prop.lawPaid.fill(this.debt, base, base + prop.scalars);
    this.memory.load(prop.source, row, this.scratch);
    for (let i = 0; i < prop.scalars; i += 1) prop.shadow[base + i] = this.scratch[i];
    for (const col of prop.cols) {
      if (col.list) prop.lists.set(base + col.first, this.memory.list(prop.source, row, col.first));
      else if (col.kind === TEXT) for (let i = 0; i < col.n; i += 1) prop.texts.set(base + col.first + i, this.memory.text(prop.source, row, col.first + i));
    }
  }

  compare(prop, row) {
    const { scratch, words, addWords } = this;
    const base = row * prop.scalars;
    if (prop.scalars === 0) return;
    this.memory.load(prop.source, row, scratch);
    const track = prop.tracks.size > 0 ? prop.tracks.get(row) : undefined;
    const old = track ? track.read : null;
    words.fill(0);
    addWords.fill(0);
    let some = false;
    for (const cell of prop.cells) {
      if (!(cell.list ? this.listMoved(prop, row, cell) : this.cellMoved(prop, cell, base, old))) continue;
      const word = cell.bit >>> 5;
      const bit = 1 << (cell.bit & 31);
      if (this.isCount(prop, row, cell, base)) addWords[word] |= bit;
      else words[word] |= bit;
      some = true;
    }
    if (!some) return;
    if (track) prop.tracks.delete(row);
    this.send(prop, row, base);
  }

  cellMoved(prop, cell, base, old) {
    const { scratch } = this;
    for (let i = cell.first; i < cell.first + cell.n; i += 1) {
      if (prop.kinds[i] === TEXT) {
        if (this.memory.text(prop.source, base / prop.scalars, i) !== prop.texts.get(base + i)) return true;
      } else if (!same(scratch[i], old ? old[i] : prop.shadow[base + i])) return true;
    }
    return false;
  }

  listMoved(prop, row, cell) {
    const now = this.memory.list(prop.source, row, cell.first);
    const old = prop.lists.get(row * prop.scalars + cell.first) ?? [];
    return now.length !== old.length || now.some((value, i) => !same(value, old[i]));
  }

  isCount(prop, row, cell, base) {
    if (!cell.adds || prop.sums.size === 0 || (this.mine[row] && ((this.isHost && !this.yielding) || this.owned(row)))) return false;
    let some = false;
    for (let i = cell.first; i < cell.first + cell.n; i += 1) {
      const value = this.scratch[i];
      const sum = prop.sums.get(base + i);
      if (sum === undefined) {
        if (!same(value, prop.shadow[base + i])) return false;
        continue;
      }
      const due = settle(prop.kinds[i], prop.shadow[base + i] + sum);
      if (Math.abs(value - due) > Math.abs(due) * 1e-5 + 1e-5) return false;
      some = true;
    }
    return some;
  }

  send(prop, row, base) {
    const { words, addWords } = this;
    let sets = 0;
    let adds = 0;
    for (let w = 0; w < prop.words; w += 1) {
      sets |= words[w];
      adds |= addWords[w];
    }
    if (adds !== 0) this.count(prop, row, base);
    for (const cell of prop.cells) {
      if ((words[cell.bit >>> 5] >>> (cell.bit & 31)) & 1) this.copy(prop, row, cell, base);
    }
    if (sets !== 0) {
      this.noticeOwner(prop, row);
      this.ask(row);
      this.touch(prop, row, words);
      for (const link of this.links) link.mark(prop, row, words, true);
    }
    if (adds !== 0) {
      this.touch(prop, row, addWords);
      for (const link of this.links) link.mark(prop, row, addWords, false);
    }
  }

  copy(prop, row, cell, base) {
    if (prop.waits.size > 0) for (let i = cell.first; i < cell.first + cell.n; i += 1) prop.waits.delete(base + i);
    if (cell.list) {
      prop.lists.set(base + cell.first, this.memory.list(prop.source, row, cell.first).slice());
      return;
    }
    for (let i = cell.first; i < cell.first + cell.n; i += 1) {
      prop.shadow[base + i] = this.scratch[i];
      if (prop.kinds[i] === TEXT) prop.texts.set(base + i, this.memory.text(prop.source, row, i));
    }
  }

  count(prop, row, base) {
    for (const cell of prop.cells) {
      if (!((this.addWords[cell.bit >>> 5] >>> (cell.bit & 31)) & 1)) continue;
      const own = this.counterOf(prop, base + cell.first, this.number, cell.n);
      if (own.gen === 0) {
        this.countGen = Math.max(this.countGen + 1, Math.floor(this.tick) + 1);
        own.gen = this.countGen;
      }
      own.tick = this.tick;
      for (let i = 0; i < cell.n; i += 1) {
        own.sums[i] += prop.sums.get(base + cell.first + i) ?? 0;
        prop.shadow[base + cell.first + i] = this.scratch[cell.first + i];
      }
    }
  }

  counterOf(prop, key, who, n) {
    let list = prop.counters.get(key);
    if (!list) prop.counters.set(key, list = []);
    let entry = list.find((other) => other.who === who);
    if (!entry) list.push(entry = { who, gen: 0, tick: this.tick, sums: new Float64Array(n) });
    return entry;
  }

  sweep() {
    for (const [key, tick] of this.tombs) {
      if (this.tick - tick < TOMB_TICKS) break;
      this.tombs.delete(key);
    }
    for (const prop of this.props) {
      for (const [key, list] of prop.counters) {
        const row = Math.floor(key / prop.scalars);
        const kept = list.filter((entry) => {
          const idle = this.tick - entry.tick;
          if (entry.who !== this.number || this.isHost) return idle < COUNT_TICKS;
          return idle < OWN_COUNT_TICKS || (this.up !== null && !this.up.isIdle(row));
        });
        if (kept.length === 0) prop.counters.delete(key);
        else if (kept.length !== list.length) prop.counters.set(key, kept);
      }
    }
  }

  isStill(prop, row) {
    return this.tick - prop.moved[row] > STILL_TICKS;
  }

  nearness(row, view) {
    if (view === null || !this.placed?.has?.[row]) return 1;
    const { shadow, scalars } = this.placed;
    let [x, y, z, at] = [0, 0, 0, row];
    let space = 0;
    for (let turn = 0; turn < 4; turn += 1) {
      const base = at * scalars;
      x += shadow[base + 2];
      y += shadow[base + 3];
      z += shadow[base + 4];
      space = shadow[base];
      const parent = this.rowOfRef(shadow[base + 1]);
      if (parent < 0 || !this.placed.has[parent]) break;
      at = parent;
    }
    const far = space === view[0] ? Math.hypot(x - view[1], y - view[2], z - view[3]) : APART_M;
    return (this.owner[row] !== 0 ? 2 : 1) / (1 + far / NEAR_M);
  }

  putRecord(w, link, row, top, parts, sizes) {
    const hold = top & HOLD;
    w.u8(top);
    link.putId(w, this.ida[row], this.idn[row]);
    if (top & NEW) w.u8(this.origin[row]);
    if (hold && this.isHost) w.uint(link.author(this.holder[row]));
    if (top & SHAPE) this.putShape(w, row);
    for (const { prop, mask } of parts) this.putProp(w, link, row, prop, mask, sizes);
    w.uint(0);
  }

  putShape(w, row) {
    const there = this.props.filter((prop) => prop.has?.[row]);
    w.uint(there.length);
    for (const prop of there) w.uint(prop.index);
  }

  hearShape(link, row, shape) {
    for (const prop of this.props) if (prop.has?.[row] && !shape.has(prop.index)) this.hearRemoved(link, row, prop);
  }

  putProp(w, link, row, prop, mask, sizes) {
    const head = (prop.index + 1) * 8;
    if (!prop.has?.[row]) {
      w.uint(head + REMOVED);
      return;
    }
    const state = link.state(prop);
    const whole = link.whole === true;
    let full = true;
    let counted = false;
    const [marks, base] = [new Uint32Array(prop.words), row * prop.scalars];
    for (let i = 0; i < prop.words; i += 1) if (((mask[i] ^ prop.every[i]) & prop.every[i]) !== 0) full = false;
    const taken = [];
    let rough = false;
    let lawful = false;
    for (const cell of prop.cells) {
      const word = cell.bit >>> 5;
      if (!((mask[word] >>> (cell.bit & 31)) & 1)) continue;
      taken.push(cell);
      if (prop.lawful && this.isLawful(prop, cell)) lawful = true;
      if (!whole && prop.counters.size > 0 && prop.counters.has(base + cell.first)) {
        counted = true;
        marks[word] |= 1 << (cell.bit & 31);
      }
      if (!whole && quantised(cell) && !this.isStill(prop, row)) rough = true;
    }
    const track = prop.tracks.size > 0 ? prop.tracks.get(row) : undefined;
    const age = track ? Math.min(255, Math.max(0, Math.round(this.tick - track.ticks[track.count - 1]))) : 0;
    const extras = (rough ? ROUGH : 0) | (age > 0 ? AGED : 0) | (counted ? COUNTED : 0) | (lawful ? LAWFUL : 0);
    w.uint(head + (full ? FULL : 0) + (extras ? EXTRAS : 0));
    if (!full) for (let i = 0; i < prop.words; i += 1) w.uint(mask[i] >>> 0);
    if (extras) w.u8(extras);
    if (age > 0) w.uint(age);
    if (counted) for (let i = 0; i < prop.words; i += 1) w.uint(marks[i] >>> 0);
    for (const cell of taken) {
      const from = w.at;
      const bit = 1 << (cell.bit & 31);
      if (marks[cell.bit >>> 5] & bit) this.putCounted(w, link, prop, cell, row, state, rough);
      else putCell(w, prop, cell, row, rough, link);
      sizes.push({ prop, cell, size: w.at - from });
    }
    if (rough && !state.rough[row]) {
      state.rough[row] = 1;
      state.roughs.push(row);
    }
  }

  isLawful(prop, cell) {
    for (let i = cell.first; i < cell.first + cell.n; i += 1) if (prop.lawful[i]) return true;
    return false;
  }

  putCounted(w, link, prop, cell, row, state, rough) {
    const list = prop.counters.get(row * prop.scalars + cell.first);
    const asSet = this.isHost || (state.sets[row * prop.words + (cell.bit >>> 5)] >>> (cell.bit & 31)) & 1;
    w.u8(asSet ? 1 : 0);
    if (asSet) putCell(w, prop, cell, row, rough, link);
    const told = asSet ? list : list.filter((entry) => entry.who === this.number);
    w.uint(told.length);
    for (const entry of told) {
      w.uint(link.author(entry.who));
      w.uint(entry.gen);
      putSums(w, prop, cell, entry.sums);
    }
  }

  readRecord(link, r) {
    const top = r.u8();
    const id = link.takeThing(r) ?? { a: 0, n: 0 };
    const origin = top & NEW ? r.u8() : 0;
    const holder = top & HOLD && !link.host ? link.authorAt(r.uint()) : 0;
    const shape = top & SHAPE ? new Set(Array.from({ length: r.uint() }, () => r.uint())) : null;
    const parts = [];
    for (let head = r.uint(); head !== 0; head = r.uint()) {
      const prop = this.props[Math.floor(head / 8) - 1];
      if (!prop) throw new RangeError('a packet names an unknown property');
      const flags = head % 8;
      const part = { prop, removed: (flags & REMOVED) !== 0, mask: prop.every, rough: false, age: 0, cells: [], values: [], counts: [] };
      parts.push(part);
      if (part.removed) continue;
      if (!(flags & FULL)) part.mask = Uint32Array.from({ length: prop.words }, () => r.uint());
      const extras = flags & EXTRAS ? r.u8() : 0;
      part.rough = (extras & ROUGH) !== 0;
      part.lawful = (extras & LAWFUL) !== 0;
      if (extras & AGED) part.age = r.uint();
      const marks = extras & COUNTED ? Array.from({ length: prop.words }, () => r.uint()) : null;
      for (const cell of prop.cells) {
        const word = cell.bit >>> 5;
        const bit = cell.bit & 31;
        if (!((part.mask[word] >>> bit) & 1)) continue;
        part.cells.push(cell);
        if (marks && (marks[word] >>> bit) & 1) {
          const values = r.u8() === 1 ? takeCell(r, prop, cell, part.rough, link) : null;
          const counts = Array.from({ length: Math.min(255, r.uint()) }, () => ({ who: link.authorAt(r.uint()), gen: r.uint(), tick: this.tick, sums: takeSums(r, prop, cell) }));
          part.values.push(values);
          part.counts.push(counts);
        } else {
          part.values.push(takeCell(r, prop, cell, part.rough, link));
          part.counts.push(null);
        }
      }
    }
    return { top, id, origin, holder, parts, shape };
  }

  hearRecord(link, r, tick, theirNow) {
    this.applyRecord(link, this.readRecord(link, r), tick, theirNow);
  }

  applyRecord(link, record, tick, theirNow) {
    const { top, id, origin, holder, parts, shape } = record;
    if (link?.isGoing(id.a, id.n)) return;
    if ((this.tombs.size > 0 && this.tombs.has(`${id.a}:${id.n}`)) || (id.a === 0 && this.fileGone.has(id.n))) {
      if (this.isHost && link) link.tellGone(id.a, id.n);
      return;
    }
    let row = this.rowOf(id.a, id.n);
    const isNew = row < 0;
    if (isNew) {
      if (!(top & NEW)) {
        if (this.isHost && link && parts.length > 0) link.tellLack(id.a, id.n);
        return;
      }
      row = this.memory.makeThing(origin === FROM_BLOCK ? id.n - PER : undefined);
      this.register(row, id.a, id.n, origin);
      if (link) link.known[row] = 2;
      if (this.isHost && link && origin === FROM_LINE) this.grant(link, row);
    }
    if (link && !this.isHost && !link.listed) link.offered.add(row);
    if (this.isHost && link) this.hearTop(link, row, top, isNew);
    else if (top & HOLD && link && !link.topPending(row, HOLD | REST)) this.hearHolder(link, row, holder);
    if (top & ASK && this.isHost && link) link.markWhole(row);
    if (this.isHost && link && !isNew && !this.mayWrite(link, row, top)) {
      this.refuse(link, row, parts);
      return;
    }
    if (shape && !this.isHost) this.hearShape(link, row, shape);
    for (const part of parts) {
      if (part.removed) this.hearRemoved(link, row, part.prop);
      else this.hearPart(link, row, part, tick, theirNow);
    }
  }

  grant(link, row) {
    this.holder[row] = link.number;
    this.granted[row] = this.tick;
    this.stirred[row] = this.tick;
    this.judge(row);
  }

  hearTop(link, row, top, isNew) {
    if (top & REST && this.holder[row] === link.number) {
      this.holder[row] = 0;
      this.judge(row);
      for (const other of this.links) other.markTop(row, HOLD);
    }
    if (!(top & HOLD) || isNew || this.owned(row)) {
      if (isNew) for (const other of this.links) if (other !== link) other.markTop(row, HOLD);
      return;
    }
    if (this.holder[row] !== link.number && this.tick - this.granted[row] >= GRANT_TICKS) {
      this.grant(link, row);
      for (const other of this.links) if (other !== link) other.markTop(row, HOLD);
    } else if (this.holder[row] !== link.number) {
      link.markTop(row, HOLD);
    }
  }

  hearHolder(link, row, holder) {
    const had = this.mine[row];
    this.holder[row] = holder;
    this.judge(row);
    if (holder === this.number) this.held.add(row);
    if (had && !this.mine[row]) {
      this.granted[row] = this.tick;
      this.held.delete(row);
      if (link.dropSets(row)) {
        link.markTop(row, ASK);
        this.markCounts(link, row);
      }
    }
  }

  markCounts(link, row) {
    for (const prop of this.props) {
      if (prop.counters.size === 0 || !prop.has?.[row]) continue;
      const mask = new Uint32Array(prop.words);
      for (const cell of prop.cells) {
        if (prop.counters.get(row * prop.scalars + cell.first)?.some((entry) => entry.who === this.number && entry.gen > 0)) mask[cell.bit >>> 5] |= 1 << (cell.bit & 31);
      }
      if (mask.some((word) => word !== 0)) link.mark(prop, row, mask, false);
    }
  }

  mayWrite(link, row, top) {
    if (top & NEW) return (this.owner[row] || (this.origin[row] === FROM_BLOCK ? this.ida[row] : this.holder[row])) === link.number;
    if (top & (HOLD | ACT)) return true;
    if (this.owned(row)) return true;
    if (this.holder[row] === link.number) return true;
    return this.holder[row] === 0 && this.tick - this.granted[row] >= GRANT_TICKS;
  }

  refuse(link, row, parts) {
    for (const part of parts) {
      const back = new Uint32Array(part.prop.words);
      let some = false;
      if (part.mask[0] & 1) {
        back[0] |= 1;
        some = true;
      }
      if (part.removed) {
        back.set(part.prop.every);
        some = true;
      }
      part.cells.forEach((cell, i) => {
        if (part.counts[i] && this.hearCounts(link, part.prop, row, cell, part.counts[i])) {
          const news = new Uint32Array(part.prop.words);
          news[cell.bit >>> 5] = 1 << (cell.bit & 31);
          this.touch(part.prop, row, news);
          this.memory.wrote(part.prop.id, row);
          for (const other of this.links) if (other !== link) other.mark(part.prop, row, news, false);
        }
        if (part.values[i] === null) return;
        back[cell.bit >>> 5] |= 1 << (cell.bit & 31);
        some = true;
      });
      if (some) link.mark(part.prop, row, back, false);
    }
    link.markTop(row, HOLD);
  }

  hearRemoved(link, row, prop) {
    if (!prop.has?.[row]) return;
    if (!this.isHost && link && link.setPending(prop, row, 0) & 1) return;
    this.clear(prop, row);
    this.memory.detach(prop.id, row);
    if (prop === this.playing) this.setOwner(row, 0);
    const mask = new Uint32Array(prop.words);
    mask[0] = 1;
    this.touch(prop, row, mask);
    if (this.isHost) for (const other of this.links) if (other !== link) other.mark(prop, row, mask, false);
  }

  hearPart(link, row, part, tick, theirNow) {
    const { prop } = part;
    const gained = !prop.has?.[row];
    if (gained) {
      if (!this.isHost && link && link.setPending(prop, row, 0) & 1) return;
      this.opened(prop);
      this.memory.attach(prop.id, row);
      prop.has[row] = 1;
      this.load(prop, row);
      prop.moved[row] = -Infinity;
    }
    const heard = new Uint32Array(prop.words);
    if (gained || part.mask[0] & 1) heard[0] |= 1;
    let some = gained;
    part.cells.forEach((cell, i) => {
      if (this.hearCell(link, row, part, cell, part.values[i], part.counts[i], tick, theirNow)) {
        heard[cell.bit >>> 5] |= 1 << (cell.bit & 31);
        some = true;
      }
    });
    if (this.isHost && link?.carried.has(row)) this.correct(link, prop, row, part.mask);
    if (!some) return;
    this.noticeOwner(prop, row);
    const stirred = this.stirred[row];
    this.touch(prop, row, gained ? prop.every : heard);
    if (link && !this.isHost) this.stirred[row] = stirred;
    this.memory.wrote(prop.id, row);
    if (this.isHost) for (const other of this.links) if (other !== link) other.mark(prop, row, gained ? prop.every : heard, false);
  }

  correct(link, prop, row, mask) {
    const late = mask.map((word, w) => word & link.carriedWord(prop, row, w));
    if (late.some((word) => word !== 0)) link.mark(prop, row, late, false);
  }

  hearCell(link, row, part, cell, values, counts, tick, theirNow) {
    const { prop } = part;
    const base = row * prop.scalars;
    if (values === null) return this.isHost && this.hearCounts(link, prop, row, cell, counts);
    const word = cell.bit >>> 5;
    const bit = 1 << (cell.bit & 31);
    if (!this.isHost && link) {
      if (link.setPending(prop, row, word) & bit) {
        this.foldCounts(prop, row, cell, counts ?? []);
        return false;
      }
      if (cell.adds) this.addOwn(prop, base, cell, values, counts);
    } else if (cell.adds) {
      this.mergeSet(link, prop, row, cell, values, counts ?? []);
    }
    if (cell.list) {
      const items = cell.list.kind === THING ? this.resolveList(prop, row, cell, values[0]) : values[0];
      prop.lists.set(base + cell.first, items);
      this.memory.storeList(prop.source, row, cell.first, items);
      return true;
    }
    this.resolve(prop, row, cell, values);
    if (part.lawful) this.hurry(prop, base, cell, theirNow);
    if (quantised(cell) && cell.glide !== 'velocity' && (!this.mine[row] || prop.tracks.has(row)) && this.glide(link, prop, row, part, cell, values, tick)) return true;
    this.write(prop, row, cell, values);
    return true;
  }

  refHere(id) {
    if (id === null) return 0;
    const row = this.rowOf(id.a, id.n);
    return row < 0 ? 0 : this.memory.refOf(row);
  }

  resolveList(prop, row, cell, ids) {
    const items = ids.map((id) => this.refHere(id));
    const spot = row * prop.scalars + cell.first;
    prop.waits.delete(spot);
    ids.forEach((id, i) => {
      if (id === null || items[i] !== 0 || !this.awaitThing(prop, row, cell.first, id)) return;
      prop.waits.set(spot, { ids });
    });
    return items;
  }

  awaitThing(prop, row, scalar, id) {
    const key = `${id.a}:${id.n}`;
    if (this.tombs.has(key)) return null;
    const slots = this.waiting.get(key) ?? [];
    slots.push({ prop, at: row, gen: this.gen[row], scalar });
    this.waiting.set(key, slots);
    if (this.waiting.size > 4096) this.waiting.delete(this.waiting.keys().next().value);
    return key;
  }

  resolve(prop, row, cell, values) {
    for (let i = 0; i < cell.n; i += 1) {
      if (prop.kinds[cell.first + i] !== THING) continue;
      const id = values[i];
      values[i] = this.refHere(id);
      const spot = row * prop.scalars + cell.first + i;
      prop.waits.delete(spot);
      if (id === null || values[i] !== 0) continue;
      const key = this.awaitThing(prop, row, cell.first + i, id);
      if (key) prop.waits.set(spot, { id: key, of: id });
    }
  }

  hurry(prop, base, cell, theirNow) {
    this.openLaw(prop);
    const steps = (this.memory.now() - theirNow) * 60;
    for (let i = cell.first; i < cell.first + cell.n; i += 1) prop.lawPaid[base + i] = this.debt - steps;
  }

  write(prop, row, cell, values) {
    const base = row * prop.scalars + cell.first;
    for (let i = 0; i < cell.n; i += 1) {
      if (prop.kinds[cell.first + i] === TEXT) prop.texts.set(base + i, values[i]);
      else prop.shadow[base + i] = values[i];
    }
    this.memory.store(prop.source, row, cell.first, cell.n, values);
    if (prop.kinds[cell.first] !== TEXT && cell.n > 0) this.reread(prop, row, cell);
  }

  reread(prop, row, cell) {
    for (let i = cell.first; i < cell.first + cell.n; i += 1) {
      if (prop.kinds[i] !== TEXT) prop.shadow[row * prop.scalars + i] = this.memory.scalar(prop.source, row, i);
    }
  }

  glide(link, prop, row, part, cell, values, tick) {
    const sampled = tick - part.age;
    let track = prop.tracks.get(row);
    const base = row * prop.scalars;
    if (!track) {
      if (!part.rough || prop.moved[row] === -Infinity || !link) return false;
      const delay = Math.max(link.delay, this.tick - sampled + 6);
      track = new Track(cell, delay);
      track.start(Math.min(sampled - 3, this.tick - delay), prop.shadow.subarray(base, base + cell.n));
      prop.tracks.set(row, track);
    }
    const jumped = track.hear(sampled, values, this.tick, !part.rough);
    link.delay = link.delay * 0.95 + track.delay * 0.05;
    for (let i = 0; i < cell.n; i += 1) prop.shadow[base + i] = values[i];
    if (jumped) {
      track.shown.set(values);
      this.memory.store(prop.source, row, 0, cell.n, values);
    }
    if (jumped || track.count <= 2) this.memory.load(prop.source, row, track.read);
    return true;
  }

  play() {
    for (const prop of this.gliders) {
      for (const [row, track] of prop.tracks) {
        const ended = track.show(this.tick);
        this.memory.store(prop.source, row, 0, track.n, track.shown);
        this.memory.load(prop.source, row, track.read);
        this.memory.wrote(prop.id, row);
        if (!ended) continue;
        prop.tracks.delete(row);
        this.reread(prop, row, prop.cells[0]);
      }
    }
  }

  hearCounts(link, prop, row, cell, counts) {
    if (!prop.has?.[row]) return false;
    const base = row * prop.scalars + cell.first;
    let some = false;
    for (const told of counts) {
      if (link && told.who !== link.number) continue;
      const entry = this.counterOf(prop, base, told.who, cell.n);
      if (entry.gen > told.gen) continue;
      if (entry.gen < told.gen) entry.sums.fill(0);
      entry.gen = told.gen;
      entry.tick = this.tick;
      for (let i = 0; i < cell.n; i += 1) {
        const more = told.sums[i] - entry.sums[i];
        entry.sums[i] = told.sums[i];
        if (more === 0) continue;
        prop.shadow[base + i] = settle(prop.kinds[cell.first + i], prop.shadow[base + i] + more);
        some = true;
      }
    }
    if (!some) return false;
    this.memory.store(prop.source, row, cell.first, cell.n, prop.shadow.subarray(base, base + cell.n));
    const mask = new Uint32Array(prop.words);
    mask[cell.bit >>> 5] |= 1 << (cell.bit & 31);
    link?.mark(prop, row, mask, false);
    return true;
  }

  mergeSet(link, prop, row, cell, values, told) {
    const key = row * prop.scalars + cell.first;
    const list = prop.counters.get(key);
    for (const seen of told) {
      const entry = this.counterOf(prop, key, seen.who, cell.n);
      if (entry.gen > seen.gen || (entry.gen === seen.gen && seen.who !== link?.number)) continue;
      entry.gen = seen.gen;
      entry.tick = this.tick;
      entry.sums.set(seen.sums);
    }
    if (!list) return;
    let more = false;
    for (const entry of list) {
      const seen = told.find((other) => other.who === entry.who && other.gen === entry.gen);
      for (let i = 0; i < cell.n; i += 1) {
        const missing = entry.sums[i] - (seen ? seen.sums[i] : 0);
        if (missing === 0) continue;
        values[i] = settle(prop.kinds[cell.first + i], values[i] + missing);
        more = true;
      }
    }
    if (!more || !link) return;
    const mask = new Uint32Array(prop.words);
    mask[cell.bit >>> 5] |= 1 << (cell.bit & 31);
    link.mark(prop, row, mask, false);
  }

  foldCounts(prop, row, cell, told) {
    if (!cell.adds) return;
    const base = row * prop.scalars + cell.first;
    let some = false;
    for (const theirs of told) {
      if (theirs.who === this.number) continue;
      const entry = this.counterOf(prop, base, theirs.who, cell.n);
      if (entry.gen > theirs.gen) continue;
      if (entry.gen < theirs.gen) entry.sums.fill(0);
      entry.gen = theirs.gen;
      entry.tick = this.tick;
      for (let i = 0; i < cell.n; i += 1) {
        const more = theirs.sums[i] - entry.sums[i];
        entry.sums[i] = theirs.sums[i];
        if (more === 0) continue;
        prop.shadow[base + i] = settle(prop.kinds[cell.first + i], prop.shadow[base + i] + more);
        some = true;
      }
    }
    if (!some) return;
    this.memory.store(prop.source, row, cell.first, cell.n, prop.shadow.subarray(base, base + cell.n));
    this.memory.wrote(prop.id, row);
    prop.moved[row] = this.tick;
  }

  addOwn(prop, base, cell, values, told) {
    const key = base + cell.first;
    const list = prop.counters.get(key);
    const own = list?.find((entry) => entry.who === this.number);
    if (!told && !own) {
      if (list) prop.counters.delete(key);
      return;
    }
    const kept = (told ?? []).filter((entry) => entry.who !== this.number);
    if (own) {
      const seen = told?.find((entry) => entry.who === this.number && entry.gen === own.gen);
      for (let i = 0; i < cell.n; i += 1) values[i] = settle(prop.kinds[cell.first + i], values[i] + own.sums[i] - (seen ? seen.sums[i] : 0));
      kept.push(own);
    }
    if (kept.length > 0) prop.counters.set(key, kept);
    else prop.counters.delete(key);
  }

  endAll(rows) {
    if (rows.length === 0) return;
    const ids = new Map(rows.map((row) => [this.memory.refOf(row), { a: this.ida[row], n: this.idn[row] }]));
    for (const row of rows) this.unregister(row);
    for (const prop of this.props) if (prop.has) for (const cell of prop.cells) this.awaitBack(prop, cell, ids);
    for (const row of rows) this.memory.end(row);
  }

  awaitBack(prop, cell, ids) {
    if (cell.list ? cell.list.kind !== THING : !prop.kinds.slice(cell.first, cell.first + cell.n).includes(THING)) return;
    for (let row = 0; row < this.size; row += 1) {
      if (!prop.has[row]) continue;
      if (cell.list) {
        const spot = row * prop.scalars + cell.first;
        const items = prop.lists.get(spot) ?? [];
        if (!items.some((ref) => ids.has(ref))) continue;
        const old = prop.waits.get(spot)?.ids;
        const back = this.resolveList(prop, row, cell, items.map((ref, i) => ids.get(ref) ?? old?.[i] ?? this.idOf(ref)));
        prop.lists.set(spot, back);
        this.memory.storeList(prop.source, row, cell.first, back);
        this.memory.wrote(prop.id, row);
        continue;
      }
      for (let i = cell.first; i < cell.first + cell.n; i += 1) {
        const spot = row * prop.scalars + i;
        const id = prop.kinds[i] === THING ? ids.get(prop.shadow[spot]) : undefined;
        if (!id) continue;
        const key = this.awaitThing(prop, row, i, id);
        if (!key) continue;
        prop.waits.set(spot, { id: key, of: id });
        prop.shadow[spot] = 0;
        prop.tracks.delete(row);
        this.memory.store(prop.source, row, i, 1, [0]);
        this.memory.wrote(prop.id, row);
      }
    }
  }

  idOf(ref) {
    const row = this.rowOfRef(ref);
    return row < 0 ? null : { a: this.ida[row], n: this.idn[row] };
  }

  hearLack(link, { a, n }) {
    const row = this.rowOf(a, n);
    if (row >= 0 && link.known[row] === 2) link.offer(row);
  }

  hearGone(link, { a, n }, away) {
    const row = this.rowOf(a, n);
    if (a === 0) this.fileGone.add(n);
    else if (n < PER && !away) this.tombs.set(`${a}:${n}`, this.tick);
    if (row < 0) return;
    if (this.isHost) for (const other of this.links) if (other !== link && other.mayKnow(row)) other.tellGone(a, n, away);
    if (away) {
      this.endAll([row]);
      return;
    }
    this.unregister(row);
    this.memory.end(row);
  }

  away(number) {
    const leaves = [];
    for (let row = 0; row < this.size; row += 1) {
      if (!this.alive[row]) continue;
      if (this.holder[row] === number) {
        this.holder[row] = 0;
        for (const link of this.links) link.markTop(row, HOLD);
      }
      const its = this.origin[row] === FROM_BLOCK ? this.ida[row] === number : this.owner[row] === number && this.origin[row] === FROM_LINE;
      if (!its) continue;
      const [a, n] = [this.ida[row], this.idn[row]];
      for (const link of this.links) if (link.mayKnow(row)) link.tellGone(a, n, true);
      leaves.push(row);
    }
    this.endAll(leaves);
  }

  isTold(row) {
    if (this.origin[row] !== FROM_FILE) return true;
    for (const prop of this.props) {
      if (!prop.touched) continue;
      for (let w = 0; w < prop.words; w += 1) if (prop.touched[row * prop.words + w] !== 0) return true;
    }
    return false;
  }

  tellAll(link, only = null) {
    for (const n of this.fileGone) link.tellGone(0, n);
    for (let row = 0; row < this.size; row += 1) {
      if (!this.alive[row] || !link.sees(row)) continue;
      if (this.origin[row] === FROM_FILE) link.known[row] = 2;
      if (only !== null && !only(row)) continue;
      if (this.origin[row] === FROM_FILE) this.tellTouched(link, row);
      else {
        link.known[row] = 0;
        link.markTop(row, HOLD);
      }
    }
  }

  tellTouched(link, row) {
    for (const prop of this.props) {
      if (!prop.touched) continue;
      const mask = prop.touched.slice(row * prop.words, (row + 1) * prop.words);
      if (mask.some((word) => word !== 0)) link.mark(prop, row, mask, !link.host);
    }
    if (this.holder[row] !== 0) link.markTop(row, HOLD);
  }

  bucketOf(row) {
    return mix(this.ida[row], this.idn[row]) % BUCKETS;
  }

  digest(link) {
    const buckets = new Uint32Array(BUCKETS);
    for (let row = 0; row < this.size; row += 1) {
      if (this.alive[row] && link.sees(row) && this.isTold(row)) buckets[this.bucketOf(row)] ^= this.hashRow(row, link);
    }
    return buckets;
  }

  hashRow(row, link) {
    let hash = mix(this.ida[row], this.idn[row]);
    for (const prop of this.props) {
      if (!prop.has?.[row] || !link.sees(row, prop)) continue;
      hash = mix(hash, prop.index + 1);
      const base = row * prop.scalars;
      if (this.tick - prop.moved[row] < RECENT_TICKS) hash = mix(hash, Math.round(this.tick));
      for (let i = 0; i < prop.scalars; i += 1) {
        const kind = prop.kinds[i];
        if (prop.lawful?.[i]) continue;
        if (kind === TEXT) hash = mix(hash, hashText(prop.texts.get(base + i) ?? ''));
        else if (kind === THING) hash = this.hashThing(hash, prop.shadow[base + i], prop.waits.get(base + i)?.of);
        else hash = hashNumber(hash, prop.shadow[base + i]);
      }
      for (const cell of prop.cells) if (cell.list) (prop.lists.get(base + cell.first) ?? []).forEach((item, i) => { hash = cell.list.kind === THING ? this.hashThing(hash, item, prop.waits.get(base + cell.first)?.ids[i]) : this.hashItem(hash, item); });
    }
    return hash;
  }

  hashThing(hash, ref, id) {
    return ref === 0 && id ? mix(mix(hash, id.a), id.n) : this.hashRef(hash, ref);
  }

  hashItem(hash, item) {
    return typeof item === 'string' ? mix(hash, hashText(item)) : hashNumber(hash, Number(item));
  }

  hashRef(hash, ref) {
    const row = this.rowOfRef(ref);
    return row < 0 ? mix(hash, 0) : mix(mix(hash, this.ida[row]), this.idn[row]);
  }

  hearNote(link, kind, bytes) {
    if (kind === NOTE_DIGEST) this.answerDigest(link, bytes);
    else if (kind === NOTE_LISTS) this.hearLists(link, bytes);
    else this.onNote(link, kind, bytes);
  }

  sendDigest(link) {
    const w = new Writer(BUCKETS * 4);
    for (const value of this.digest(link)) w.u32(value);
    link.digestAt = this.births;
    link.note(NOTE_DIGEST, w.done());
  }

  answerDigest(link, bytes) {
    const r = new Reader(bytes);
    const own = this.digest(link);
    const differs = own.map((value) => (r.u32() === value ? 0 : 1));
    const lists = Array.from({ length: BUCKETS }, () => []);
    this.tellAll(link, (row) => {
      const bucket = this.bucketOf(row);
      if (!differs[bucket]) {
        link.known[row] = 2;
        return false;
      }
      if (this.origin[row] !== FROM_FILE) lists[bucket].push(row);
      link.markTop(row, SHAPE);
      return true;
    });
    const w = new Writer();
    for (let bucket = 0; bucket < BUCKETS; bucket += 1) {
      if (!differs[bucket]) continue;
      w.uint(bucket);
      w.uint(lists[bucket].length);
      for (const row of lists[bucket]) {
        w.u32(this.ida[row]);
        w.u32(this.idn[row]);
      }
    }
    link.note(NOTE_LISTS, w.done());
    link.ready = true;
  }

  hearLists(link, bytes) {
    link.listed = true;
    const lacking = [];
    const r = new Reader(bytes);
    const there = new Set();
    const buckets = new Set();
    while (r.left > 0) {
      buckets.add(r.uint());
      for (let left = r.uint(); left > 0; left -= 1) there.add(`${r.u32()}:${r.u32()}`);
    }
    for (let row = 0; row < this.size; row += 1) {
      if (!this.alive[row] || this.born[row] > link.digestAt || !buckets.has(this.bucketOf(row))) continue;
      if (this.origin[row] === FROM_FILE) {
        if (this.isTold(row)) link.markTop(row, ASK);
        continue;
      }
      if (link.offered.has(row) || there.has(`${this.ida[row]}:${this.idn[row]}`)) continue;
      if (this.mine[row] || (this.tick - this.stirred[row] < RECENT_TICKS && this.ida[row] === this.maker)) {
        link.offer(row);
        continue;
      }
      lacking.push(row);
    }
    this.endAll(lacking);
  }

  join(link, old, resume) {
    this.endAll(this.othersSecrets());
    this.dropHidden();
    for (let row = 0; row < this.size; row += 1) {
      if (!this.alive[row]) continue;
      link.known[row] = 2;
      if (this.isKept(row) || (this.mine[row] && this.ida[row] === this.maker && this.origin[row] === FROM_LINE)) {
        link.offer(row);
      } else if (this.mine[row] && this.holder[row] === this.number) {
        this.tellTouched(link, row);
        link.markTop(row, HOLD);
      }
      if (old) this.carryPending(link, old, row);
      if (resume) this.markCounts(link, row);
    }
    if (resume) {
      for (const key of this.tombs.keys()) {
        const [a, n] = key.split(':').map(Number);
        link.tellGone(a, n);
      }
      for (const n of this.fileGone) link.tellGone(0, n);
    }
    if (old) for (const { a, n, away, lack } of old.gones.values()) if (!lack) link.tellGone(a, n, away);
  }

  dropHidden() {
    for (const prop of this.hidden) {
      if (prop.has === null) continue;
      for (let row = 0; row < this.size; row += 1) {
        if (!prop.has[row] || this.ownerOf(row) === this.number) continue;
        this.clear(prop, row);
        this.memory.detach(prop.id, row);
      }
    }
  }

  othersSecrets() {
    const rows = [];
    for (let row = 0; row < this.size; row += 1) if (this.alive[row] && this.secret[row] && this.ida[row] !== this.number) rows.push(row);
    return rows;
  }

  carryPending(link, old, row) {
    for (const prop of this.props) {
      const state = old.states[prop.index];
      if (!state) continue;
      for (const asSet of [true, false]) {
        const mask = Uint32Array.from({ length: prop.words }, (_, w) => {
          const at = row * prop.words + w;
          return (state.dirty[at] | state.fly[at]) & (asSet ? state.sets[at] : ~state.sets[at]);
        });
        if (mask.some((word) => word !== 0)) link.mark(prop, row, mask, asSet);
      }
    }
    if (old.tops[row] | old.topFly[row]) link.markTop(row, (old.tops[row] | old.topFly[row]) & ~NEW);
  }

  restart() {
    const kept = [];
    for (let row = 0; row < this.size; row += 1) {
      if (!this.alive[row]) continue;
      if (this.isKept(row)) kept.push(row);
      else this.unregister(row);
    }
    this.memory.drain(() => {});
    this.tombs.clear();
    this.fileGone.clear();
    this.waiting.clear();
    const stays = new Set(kept);
    this.memory.restart((row) => stays.has(row));
    this.memory.drain((kind, id, row) => {
      if (kind === 4) {
        if (row < this.size && this.alive[row] && !stays.has(row)) this.unregister(row);
        return;
      }
      if (row >= this.size || !this.alive[row] || stays.has(row)) return;
      const prop = this.byId.get(id);
      if (!prop || kind === 3) return;
      if (kind === 2) {
        if (prop.has?.[row]) this.clear(prop, row);
        return;
      }
      this.opened(prop);
      prop.has[row] = 1;
      this.load(prop, row);
      this.noticeOwner(prop, row);
    });
    this.fresh.clear();
    this.held.clear();
  }

  record(row, link) {
    const parts = this.props.filter((prop) => prop.has?.[row]).map((prop) => ({ prop, mask: prop.every }));
    const w = new Writer();
    this.putRecord(w, link, row, NEW, parts, []);
    return w.done();
  }

  touchedRecord(row, link) {
    if (this.origin[row] !== FROM_FILE) return this.record(row, link);
    const parts = this.props.filter((prop) => prop.touched).map((prop) => ({ prop, mask: prop.touched.slice(row * prop.words, (row + 1) * prop.words) })).filter(({ mask }) => mask.some((word) => word !== 0));
    if (parts.length === 0) return null;
    const w = new Writer();
    this.putRecord(w, link, row, 0, parts, []);
    return w.done();
  }
}
