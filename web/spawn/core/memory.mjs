import { keyWord } from '../device/keys.mjs';
import { engine, setEngine } from './engine.mjs';
import { CELL, layOut, ROW_BITS, ROW_MASK, ROWS, spreadGroup } from './layout.mjs';
import { plain, SIDE } from './plain.mjs';
import { run } from './run.mjs';

export const MARK = Object.freeze({ every: 63, laid: 1024 | 61, physics: 1, sync: 2, draw: 4, watch: 8, told: 128 });
const EVERY = 63;
const QUIET = EVERY & ~MARK.sync;
const LAW = 256;
const ADDED = 512;
const LAID = 1024;
const CROSSED = 1 << 30;
const WHOLE = -1;
const CARRIED = 1 << 29;
const EMPTY_PAGE = Object.freeze(new Array(256).fill(undefined));
const GENERATIONS = 1 << (30 - ROW_BITS);
const SPARE_LEAST = 1024;
const TAU = Math.PI * 2;
const LOG_LEAST = 4096;

export const views = { f: new Float32Array(0), i: new Int32Array(0), u: new Uint32Array(0), b: new Uint8Array(0), d: new Uint8Array(0), s: new Uint32Array(0), n: new Float64Array(0) };
export const props = [];
export const byName = new Map();
export const folders = new Map();
export const things = new Int32Array(ROWS);
export const worn = new Map();
export const lens = { on: null };
const extras = new Map();
export const state = { net: null, hand: null, high: 1, alive: 0, tick: 0, now: 0, scale: 1, epoch: 0, age: 0, players: null, group: null, onEnd: null, onRestart: null, onRefill: null, changes: 0 };
export const own = new Uint8Array(ROWS);
export const perPlayerRow = new Uint8Array(ROWS);
export const groupRow = new Float64Array(ROWS);
export const born = new Float64Array(ROWS);
const keyRow = new Map();
const cellRow = new Int32Array(ROWS);
const carrierRow = new Uint32Array(ROWS);
const riders = new Map();
const generation = new Uint32Array(ROWS);
const texts = [''];
const spareTexts = [];
const lists = [null];
const spareLists = [];
const blocks = new Map();
let spareRows = [];
let spareAt = 0;
const lasting = new Uint8Array(ROWS);
const passing = new Array(GENERATIONS).fill(null);
let passed = 0;
const cooling = [];
const slack = [];
const events = [];
const typedLeaves = new Map();
const whole = new Float64Array(1);
const halves = new Uint32Array(whole.buffer);
let plan = null;
let bump = 0;
let births = 0;
let makings = [];

export const riding = { of: riders };

export function look() {
  const { buffer } = engine.memory;
  const at = engine.memory_arena();
  const words = engine.memory_words();
  if (views.u.buffer === buffer && views.u.byteOffset === at && views.u.length === words) return;
  views.u = new Uint32Array(buffer, at, words);
  views.f = new Float32Array(buffer, at, words);
  views.i = new Int32Array(buffer, at, words);
  views.b = new Uint8Array(buffer, at, words * 4);
  views.d = new Uint8Array(buffer, engine.memory_dirty(), words >> 6);
  views.s = new Uint32Array(buffer, engine.memory_side(), SIDE.WORDS);
  views.n = new Float64Array(buffer, engine.memory_side() + SIDE.NUMBERS * 4, 32);
}

const fresh = () => {
  if (views.u.length === 0) look();
};

function reserve(words) {
  const spare = blocks.get(words);
  if (spare !== undefined && spare.length !== 0) {
    const at = spare.pop();
    views.u.fill(0, at, at + words);
    return at;
  }
  if (bump + words > views.u.length) {
    engine.memory_grow(Math.max(bump + words, views.u.length * 2));
    look();
  }
  const at = bump;
  bump += words;
  return at;
}

function release(at, words) {
  let spare = blocks.get(words);
  if (spare === undefined) blocks.set(words, spare = []);
  spare.push(at);
}

export function soil(at, words) {
  for (let block = at >> 6; block <= (at + words - 1) >> 6; block += 1) views.d[block] = 1;
}

export function stir(row) {
  const s = views.s;
  const word = SIDE.STIRRED + (row >> 5);
  const bit = 1 << (row & 31);
  if (s[word] & bit) return;
  s[word] |= bit;
  s[SIDE.QUEUE + s[SIDE.QUEUED]] = row;
  s[SIDE.QUEUED] += 1;
}

export function address(id, row) {
  const prop = props[id];
  fresh();
  const page = views.u[prop.table + (row >> prop.shift)];
  if (page === 0) return 0;
  const nth = row & prop.mask;
  return (views.u[page + (nth >> 5)] >>> (nth & 31)) & 1 ? page + prop.head + nth * prop.stride : 0;
}

export const has = (id, row) => address(id, row) !== 0;
const markOf = (prop, row) => (views.u[prop.table + (row >> prop.shift)] + prop.marks) * 4 + (row & prop.mask);

class Log {
  constructor() {
    this.rows = new Int32Array(256);
    this.masks = new Int32Array(256);
    this.last = new Float64Array(256);
    this.first = 0;
    this.count = 0;
    this.heard = 0;
    this.readers = new Set();
  }

  note(row, mask) {
    if (row >= this.last.length) {
      const last = new Float64Array(Math.max(row + 1, this.last.length * 2));
      last.set(this.last);
      this.last = last;
    }
    const at = this.last[row] - 1;
    if (at >= this.heard && at >= this.first) {
      this.masks[at - this.first] |= mask;
      return;
    }
    if (this.count === this.rows.length) this.room();
    this.rows[this.count] = row;
    this.masks[this.count] = mask;
    this.count += 1;
    this.last[row] = this.first + this.count;
  }

  get end() {
    return this.first + this.count;
  }

  room() {
    let least = this.end;
    for (const reader of this.readers) least = Math.min(least, reader.at);
    if (least - this.first < this.count / 2 && this.count >= Math.max(LOG_LEAST, state.alive * 2)) {
      least = this.first + (this.count >> 1);
      for (const reader of this.readers) reader.lag(this, least);
    }
    const passed = least - this.first;
    const kept = this.count - passed;
    const size = kept > this.rows.length / 2 ? this.rows.length * 2 : this.rows.length;
    const rows = new Int32Array(size);
    const masks = new Int32Array(size);
    rows.set(this.rows.subarray(passed, this.count));
    masks.set(this.masks.subarray(passed, this.count));
    this.rows = rows;
    this.masks = masks;
    this.first += passed;
    this.count = kept;
  }
}

export class Reader {
  constructor(prop, law) {
    this.prop = prop;
    this.log = law ? (prop.laws ??= new Log()) : (prop.log ??= new Log());
    this.at = this.log.end;
    this.owed = new Map();
    this.log.readers.add(this);
    this.log.heard = this.log.end;
  }

  lag(log, to) {
    if (this.at >= to) return;
    for (let k = this.at - log.first; k < to - log.first; k += 1) this.owed.set(log.rows[k], (this.owed.get(log.rows[k]) ?? 0) | log.masks[k]);
    this.at = to;
  }

  read(visit) {
    const { log } = this;
    if (this.owed.size !== 0) {
      const { owed } = this;
      this.owed = new Map();
      for (const [row, mask] of owed) visit(row, mask);
    }
    const { end, rows, masks, first } = log;
    const from = this.at - first;
    const count = end - this.at;
    this.at = end;
    log.heard = Math.max(log.heard, end);
    for (let k = 0; k < count; k += 1) visit(rows[from + k], masks[from + k]);
  }

  get news() {
    return this.at !== this.log.end || this.owed.size !== 0;
  }

  mark() {
    this.log.heard = this.log.end;
    return this.log.end;
  }

  skip() {
    this.owed.clear();
    this.at = this.log.end;
    this.log.heard = this.log.end;
  }

  close() {
    this.log.readers.delete(this);
  }
}

export const MASK = Object.freeze({ crossed: CROSSED, whole: WHOLE });

function enter(row, shared, byRoom = false) {
  const { add, rule } = run;
  run.add = 0;
  if (add === 2) return QUIET | LAW;
  if (!shared || own[row] === 1) return EVERY;
  if (byRoom && state.net !== null && rule < 2) return state.net.isHost ? (add === 1 ? EVERY | ADDED : EVERY) : 0;
  if (rule === 0) return 0;
  if (add === 1) return EVERY | ADDED;
  if (rule === 2) {
    if (state.net !== null) state.net.claim(row);
    return EVERY;
  }
  return rule === 3 ? QUIET | LAID : EVERY;
}

function after(leaf, row, how, part, mask, delta) {
  const { prop } = leaf;
  if (how & LAW) {
    if (prop.laws !== null) prop.laws.note(row, mask);
    if (mask & CROSSED && prop.log !== null) prop.log.note(row, CARRIED | CROSSED);
    if (state.net !== null && leaf.shared && own[row] === 0) state.net.lawed(prop.id, row, leaf.scalar + part);
  } else {
    if (prop.log !== null) prop.log.note(row, mask);
    if (how & ADDED && state.net !== null) state.net.added(prop.id, row, leaf.scalar + part, delta);
  }
  if (prop.stirs) stir(row);
}

export function putFloat(leaf, row, at, mark, part, value) {
  let how = EVERY;
  if (run.rule !== 1 || run.add !== 0 || leaf.prop.server) {
    how = enter(row, leaf.shared, leaf.prop.server);
    if (how === 0) return;
  }
  if (views.u.length === 0) look();
  const next = value < leaf.low ? leaf.low : value > leaf.high ? leaf.high : +value;
  const delta = next - views.f[at];
  views.f[at] = next;
  views.b[mark] |= how;
  views.d[at >> 6] = 1;
  const { prop } = leaf;
  if (prop.log !== null || prop.laws !== null || how > EVERY || prop.stirs) after(leaf, row, how, part, leaf.bit, delta);
}

export function putWord(leaf, row, at, mark, part, value) {
  let how = EVERY;
  if (run.rule !== 1 || run.add !== 0 || leaf.prop.server) {
    how = enter(row, leaf.shared, leaf.prop.server);
    if (how === 0) return;
  }
  if (views.u.length === 0) look();
  const delta = value - (leaf.low < 0 ? views.i[at] : views.u[at]);
  views.u[at] = value;
  views.b[mark] |= how;
  views.d[at >> 6] = 1;
  const { prop } = leaf;
  if (prop.log !== null || prop.laws !== null || how > EVERY) after(leaf, row, how, part, leaf.bit, delta);
  if (prop.isPlayer) state.changes += 1;
}

const whole32 = (leaf, value) => {
  const next = Math.trunc(value);
  return next > leaf.low ? (next < leaf.high ? next : leaf.high) : next <= leaf.low ? leaf.low : Math.max(0, leaf.low);
};

export function putSlow(leaf, row, at, mark, part, value) {
  let how = EVERY;
  if (run.rule !== 1 || run.add !== 0 || leaf.prop.server) {
    how = enter(row, leaf.shared, leaf.prop.server);
    if (how === 0) return;
  }
  fresh();
  let delta = 0;
  if (leaf.kind === 'time' || leaf.kind === 'since') {
    delta = value - timeOf(at);
    setTime(at, +value);
  } else setText(at, value);
  views.b[mark] |= how;
  soil(at, leaf.words);
  after(leaf, row, how, part, leaf.bit, delta);
}

export function timeOf(at) {
  halves[0] = views.u[at + 1];
  halves[1] = views.u[at + 2];
  return whole[0];
}

export function setTime(at, seconds) {
  whole[0] = seconds;
  views.u[at + 1] = halves[0];
  views.u[at + 2] = halves[1];
  views.f[at] = seconds === 0 ? 0 : seconds - state.epoch;
}

export const textOf = (at) => texts[views.u[at]];

export function setText(at, value) {
  const text = value === null || value === undefined ? '' : String(value);
  const slot = views.u[at];
  if (slot !== 0) texts[slot] = text;
  else if (text !== '') {
    const next = spareTexts.length !== 0 ? spareTexts.pop() : texts.length;
    texts[next] = text;
    views.u[at] = next;
  }
}

function freeText(at) {
  const slot = views.u[at];
  if (slot === 0) return;
  texts[slot] = '';
  spareTexts.push(slot);
  views.u[at] = 0;
}

export const thingOf = (handle) => (handle !== 0 && things[handle & ROW_MASK] === handle ? handle : null);
export const handleOf = (row) => things[row];
export const rowOf = (thing) => (typeof thing === 'number' && things[thing & ROW_MASK] === thing ? thing & ROW_MASK : 0);
export const rowOfHandle = (handle) => rowOf(handle) || -1;
export const thingAt = (row) => things[row] || null;

const refOf = (leaf, value) => {
  if (value === null || value === undefined) return 0;
  if (typeof value !== 'number') throw new TypeError(`${leaf.prop.name}${leaf.name && `.${leaf.name}`} holds a thing or null, not ${typeof value === 'object' ? 'an object' : JSON.stringify(value)}`);
  return rowOf(value) === 0 ? 0 : value;
};

const playerAt = (number) => (number === 0 || state.players === null ? null : state.players.at(number));
const numberOf = (value) => {
  if (value === null || value === undefined) return 0;
  if (typeof value === 'number') return value;
  if (typeof value.number === 'number') return value.number;
  return parseInt(String(value).slice(0, 8), 16) || 0;
};
const placeOfValue = (leaf, value) => {
  const at = leaf.places.get(value);
  if (at === undefined) throw new TypeError(`${leaf.prop.name}${leaf.name && `.${leaf.name}`} is one of ${leaf.values.join(', ')}, not ${JSON.stringify(value)}`);
  return at;
};

export function wordFor(leaf, value) {
  switch (leaf.kind) {
    case 'bool': return value ? 1 : 0;
    case 'enum': return placeOfValue(leaf, value);
    case 'thing': return refOf(leaf, value);
    case 'player': return numberOf(value);
    case 'key': return typeof value === 'number' ? value : keyWord(value);
    default: return whole32(leaf, value);
  }
}

function readElement(leaf, at) {
  const { u, f, i } = views;
  switch (leaf.kind) {
    case 'f32': return f[at];
    case 'i8': case 'i16': case 'i32': return i[at];
    case 'bool': return u[at] !== 0;
    case 'enum': return leaf.values[u[at]];
    case 'text': return texts[u[at]];
    case 'time': case 'since': return timeOf(at);
    case 'player': return playerAt(u[at]);
    case 'thing': return thingOf(u[at]);
    case 'vec2': return [f[at], f[at + 1]];
    case 'vec3': case 'rotation': case 'color': return [f[at], f[at + 1], f[at + 2]];
    case 'vec4': case 'quat': return [f[at], f[at + 1], f[at + 2], f[at + 3]];
    case 'position': return [thingOf(u[at + 1]) ?? u[at], i[at + 2] * CELL + f[at + 5], i[at + 3] * CELL + f[at + 6], i[at + 4] * CELL + f[at + 7]];
    default: return u[at];
  }
}

const AXES = ['x', 'y', 'z', 'w'];
const HUES = ['l', 'c', 'h'];
const scratch = [0, 0, 0, 0];

function numbersOf(leaf, value, count, names = AXES) {
  if (typeof value === 'number') scratch.fill(value, 0, count);
  else if (value === null || typeof value !== 'object') throw new TypeError(`${leaf.prop.name}${leaf.name && `.${leaf.name}`} holds ${count} numbers, not ${JSON.stringify(value)}`);
  else if (typeof value[Symbol.iterator] === 'function') {
    let k = 0;
    for (const item of value) if (k < count) scratch[k++] = +item;
    while (k < count) scratch[k++] = 0;
  } else for (let k = 0; k < count; k += 1) scratch[k] = +(value[names[k]] ?? (leaf.starts?.[k] ?? 0));
  return scratch;
}

export function turnOf(out, x, y, z) {
  const cx = Math.cos(x / 2);
  const sx = Math.sin(x / 2);
  const cy = Math.cos(y / 2);
  const sy = Math.sin(y / 2);
  const cz = Math.cos(z / 2);
  const sz = Math.sin(z / 2);
  out[0] = sx * cy * cz + cx * sy * sz;
  out[1] = cx * sy * cz - sx * cy * sz;
  out[2] = cx * cy * sz - sx * sy * cz;
  out[3] = cx * cy * cz + sx * sy * sz;
  return out;
}

export function anglesOf(out, x, y, z, w) {
  const length = Math.hypot(x, y, z, w) || 1;
  const [a, b, c, d] = [x / length, y / length, z / length, w / length];
  const sine = 2 * (d * a - b * c);
  if (Math.abs(sine) > 0.9999999) {
    out[0] = Math.sign(sine) * Math.PI / 2;
    out[1] = Math.atan2(2 * (d * b - a * c), 1 - 2 * (b * b + c * c));
    out[2] = 0;
    if (Math.abs(1 - 2 * (b * b + c * c)) + Math.abs(2 * (d * b - a * c)) < 1e-9) out[1] = 0;
    return out;
  }
  out[0] = Math.asin(sine);
  out[1] = Math.atan2(2 * (a * c + d * b), 1 - 2 * (a * a + b * b));
  out[2] = Math.atan2(2 * (a * b + d * c), 1 - 2 * (a * a + c * c));
  return out;
}

const wrap = (angle) => (angle > Math.PI || angle <= -Math.PI ? angle - TAU * Math.ceil((angle - Math.PI) / TAU) : angle);
const turn = [0, 0, 0, 0];
const angles = [0, 0, 0];

function writeTurn(at) {
  const { f } = views;
  turnOf(turn, f[at], f[at + 1], f[at + 2]);
  for (let k = 0; k < 4; k += 1) f[at + 3 + k] = turn[k];
}

function writeRotation(leaf, at, value) {
  const { f } = views;
  const four = value !== null && typeof value === 'object' && (value.w !== undefined || value.length === 4 || value.qw !== undefined);
  if (!four || value instanceof Rotation) {
    const [x, y, z] = numbersOf(leaf, value, 3);
    f[at] = wrap(x);
    f[at + 1] = wrap(y);
    f[at + 2] = wrap(z);
    writeTurn(at);
    return;
  }
  const [x, y, z, w] = numbersOf(leaf, value, 4);
  const length = Math.hypot(x, y, z, w) || 1;
  anglesOf(angles, x, y, z, w);
  for (let k = 0; k < 3; k += 1) f[at + k] = angles[k];
  f[at + 3] = x / length;
  f[at + 4] = y / length;
  f[at + 5] = z / length;
  f[at + 6] = (length === 1 && w === 0 && x === 0 && y === 0 && z === 0 ? 1 : w) / length;
}

function writeAxis(at, axis, value) {
  const cell = Math.floor(value / CELL);
  const was = views.i[at + 2 + axis];
  views.i[at + 2 + axis] = cell;
  views.f[at + 5 + axis] = value - cell * CELL;
  return views.i[at + 2 + axis] !== was;
}

function writePosition(leaf, at, value) {
  const { u } = views;
  let from = null;
  let xyz = value;
  if (value === null || typeof value !== 'object') throw new TypeError(`${leaf.prop.name}${leaf.name && `.${leaf.name}`} is [space, x, y, z], not ${JSON.stringify(value)}`);
  if (typeof value[Symbol.iterator] === 'function') {
    const [space, x = 0, y = 0, z = 0] = value;
    from = space;
    writeAxis(at, 0, x);
    writeAxis(at, 1, y);
    writeAxis(at, 2, z);
  } else {
    xyz = value;
    from = value.parent ?? value.space ?? 0;
    AXES.slice(0, 3).forEach((axis, k) => writeAxis(at, k, xyz[axis] ?? 0));
  }
  const parent = rowOf(from) === 0 ? 0 : from;
  const space = typeof from === 'number' && parent === 0 ? from >>> 0 : 0;
  u[at] = space;
  u[at + 1] = parent;
}

export function writeElement(leaf, at, value) {
  const { u, f } = views;
  switch (leaf.kind) {
    case 'f32': f[at] = value < leaf.low ? leaf.low : value > leaf.high ? leaf.high : +value; break;
    case 'time': case 'since': setTime(at, +value); break;
    case 'text': setText(at, value); break;
    case 'vec2': case 'vec3': case 'vec4': case 'quat': case 'color': {
      const from = numbersOf(leaf, value, leaf.size, leaf.kind === 'color' ? HUES : AXES);
      for (let k = 0; k < leaf.size; k += 1) f[at + k] = from[k];
      break;
    }
    case 'rotation': writeRotation(leaf, at, value); break;
    case 'position': writePosition(leaf, at, value); break;
    default: u[at] = wordFor(leaf, value);
  }
}

function moved(row, at) {
  const { i, u } = views;
  const cell = (Math.imul(i[at + 2], 73856093) ^ Math.imul(i[at + 3], 19349663) ^ Math.imul(i[at + 4], 83492791) ^ Math.imul(u[at], 2654435761 | 0) ^ u[at + 1]) | 0;
  if (cellRow[row] === cell) return 0;
  cellRow[row] = cell;
  return CROSSED;
}

function ride(row, handle) {
  const was = carrierRow[row];
  const next = rowOf(handle);
  if (was === next) return;
  if (was !== 0) {
    const on = riders.get(was);
    if (on !== undefined && on.delete(row) && on.size === 0) riders.delete(was);
  }
  carrierRow[row] = next;
  if (next === 0) return;
  const on = riders.get(next);
  if (on === undefined) riders.set(next, new Set([row]));
  else on.add(row);
}

const start = (view, leaf, offset) => {
  view.__p = null;
  view.__a = 0;
  view.__k = 0;
  view.__r = 0;
  view.__l = leaf;
  view.__o = offset;
};

class View {
  constructor(leaf, offset, root) {
    start(this, leaf, offset);
    this.__p = root ?? this;
  }
}

const hidden = (of, name, get, set) => Object.defineProperty(of.prototype, name, { configurable: true, enumerable: false, get, set });
const shown = (of, name, get, set) => Object.defineProperty(of.prototype, name, { configurable: true, enumerable: true, get, set });

function vector(names) {
  const Vec = class extends View {
    *[Symbol.iterator]() {
      for (let k = 0; k < names.length; k += 1) yield this[k];
    }

    toJSON() {
      return [...this];
    }

    toString() {
      return [...this].join(',');
    }
  };
  Vec.prototype.length = names.length;
  names.forEach((name, k) => {
    const get = new Function('views', 'look', `return function () { const at = this.__p.__a + this.__o + ${k}; const v = views.f[at]; return v === undefined ? (look(), views.f[at]) : v; }`)(views, look);
    const set = new Function('put', `return function (value) { const p = this.__p; put(this.__l, p.__r, p.__a + this.__o + ${k}, p.__k, ${k}, value); }`)(putFloat);
    shown(Vec, name, get, set);
    hidden(Vec, k, get, set);
  });
  return Vec;
}

const Vec2 = vector(['x', 'y']);
const Vec3 = vector(['x', 'y', 'z']);
const Vec4 = vector(['x', 'y', 'z', 'w']);
const Color = vector(['l', 'c', 'h']);

class Rotation extends View {
  axis(k) {
    const at = this.__p.__a + this.__o + k;
    const v = views.f[at];
    return v === undefined ? (look(), views.f[at]) : v;
  }

  setAxis(k, value) {
    const p = this.__p;
    const leaf = this.__l;
    let how = EVERY;
    if (run.rule !== 1 || run.add !== 0 || leaf.prop.server) {
      how = enter(p.__r, leaf.shared, leaf.prop.server);
      if (how === 0) return;
    }
    if (views.u.length === 0) look();
    const at = p.__a + this.__o;
    const delta = value - views.f[at + k];
    views.f[at + k] = wrap(+value);
    writeTurn(at);
    views.b[p.__k] |= how;
    views.d[(at + k) >> 6] = 1;
    views.d[(at + 3) >> 6] = 1;
    views.d[(at + 6) >> 6] = 1;
    after(leaf, p.__r, how, k, leaf.bit, delta);
  }

  setTurn(k, value) {
    const p = this.__p;
    const leaf = this.__l;
    const how = enter(p.__r, leaf.shared, leaf.prop.server);
    if (how === 0) return;
    fresh();
    const { f } = views;
    const at = p.__a + this.__o;
    const was = f[at + 1];
    f[at + 3 + k] = +value;
    anglesOf(angles, f[at + 3], f[at + 4], f[at + 5], f[at + 6]);
    for (let n = 0; n < 3; n += 1) f[at + n] = angles[n];
    views.b[p.__k] |= how;
    soil(at, 7);
    after(leaf, p.__r, how, 1, leaf.bit, f[at + 1] - was);
  }

  *[Symbol.iterator]() {
    for (let k = 0; k < 3; k += 1) yield this.axis(k);
  }

  toJSON() {
    return [...this];
  }
}
Rotation.prototype.length = 3;
AXES.slice(0, 3).forEach((name, k) => {
  const get = new Function(`return function () { return this.axis(${k}); }`)();
  const set = new Function(`return function (value) { this.setAxis(${k}, value); }`)();
  shown(Rotation, name, get, set);
  hidden(Rotation, k, get, set);
  hidden(Rotation, `q${name}`, function quaternion() { return this.axis(3 + k); }, function turned(value) { this.setTurn(k, value); });
});
hidden(Rotation, 'qw', function quaternion() { return this.axis(6); }, function turned(value) { this.setTurn(3, value); });

class Position extends View {
  coordinate(axis) {
    const at = this.__p.__a + this.__o;
    const cell = views.i[at + 2 + axis];
    if (cell === undefined) {
      look();
      return this.coordinate(axis);
    }
    return cell * CELL + views.f[at + 5 + axis];
  }

  setCoordinate(axis, value) {
    const p = this.__p;
    const leaf = this.__l;
    let how = EVERY;
    if (run.rule !== 1 || run.add !== 0 || leaf.prop.server) {
      how = enter(p.__r, leaf.shared, leaf.prop.server);
      if (how === 0) return;
    }
    if (views.u.length === 0) look();
    const at = p.__a + this.__o;
    const delta = value - (views.i[at + 2 + axis] * CELL + views.f[at + 5 + axis]);
    const crossed = writeAxis(at, axis, +value) && leaf.prop.isAt ? moved(p.__r, at) : 0;
    views.b[p.__k] |= how;
    views.d[(at + 2 + axis) >> 6] = 1;
    views.d[(at + 5 + axis) >> 6] = 1;
    after(leaf, p.__r, how, 2 + axis, leaf.bit | crossed, delta);
  }

  get parent() {
    fresh();
    return thingOf(views.u[this.__p.__a + this.__o + 1]);
  }

  set parent(thing) {
    this.space = thing ?? 0;
  }

  get space() {
    fresh();
    const at = this.__p.__a + this.__o;
    let handle = views.u[at + 1];
    if (handle === 0) return views.u[at];
    for (let k = 0; k < 64; k += 1) {
      const carrier = thingOf(handle);
      const on = carrier === null ? 0 : address(atProp.id, carrier & ROW_MASK);
      if (on === 0) return 0;
      handle = views.u[on + 1];
      if (handle === 0) return views.u[on];
    }
    return 0;
  }

  set space(value) {
    const p = this.__p;
    const leaf = this.__l;
    const how = enter(p.__r, leaf.shared, leaf.prop.server);
    if (how === 0) return;
    fresh();
    const at = p.__a + this.__o;
    const parent = rowOf(value) === 0 ? 0 : value;
    views.u[at] = parent === 0 ? whole32({ low: 0, high: 4294967295 }, value ?? 0) : 0;
    views.u[at + 1] = parent;
    let crossed = 0;
    if (leaf.prop.isAt) {
      ride(p.__r, parent);
      crossed = moved(p.__r, at);
    }
    views.b[p.__k] |= how;
    soil(at, 2);
    after(leaf, p.__r, how, 0, leaf.bit | crossed, 0);
  }

  *[Symbol.iterator]() {
    yield this.parent ?? this.space;
    for (let axis = 0; axis < 3; axis += 1) yield this.coordinate(axis);
  }

  toJSON() {
    return [this.space, this.x, this.y, this.z];
  }
}
Position.prototype.length = 4;
AXES.slice(0, 3).forEach((name, k) => {
  const get = new Function(`return function () { return this.coordinate(${k}); }`)();
  const set = new Function(`return function (value) { this.setCoordinate(${k}, value); }`)();
  shown(Position, name, get, set);
  hidden(Position, k + 1, get, set);
});
hidden(Position, 0, function from() { return this.parent ?? this.space; }, function to(value) { this.space = value; });

const VIEWS = { vec2: Vec2, vec3: Vec3, vec4: Vec4, quat: Vec4, color: Color, rotation: Rotation, position: Position };

class Items {
  constructor(root, leaf) {
    this.p = root;
    this.leaf = leaf;
    this.waits = false;
    this.block = 0;
    this.room = 0;
    this.target = [];
    this.proxy = new Proxy(this.target, this);
  }

  take(value) {
    const { leaf } = this;
    switch (leaf.kind) {
      case 'f32': return Math.fround(value < leaf.low ? leaf.low : value > leaf.high ? leaf.high : value);
      case 'bool': return Boolean(value);
      case 'enum': placeOfValue(leaf, value); return value;
      case 'text': return value === null || value === undefined ? '' : String(value);
      case 'time': case 'since': return +value;
      case 'player': return playerAt(numberOf(value));
      case 'thing': return refOf(leaf, value) === 0 ? null : value;
      case 'key': return wordFor(leaf, value);
      case 'vec2': case 'vec3': case 'vec4': case 'quat': case 'color': return Array.from(numbersOf(leaf, value, leaf.size).slice(0, leaf.size), Math.fround);
      case 'position': case 'rotation': return Array.isArray(value) ? value.slice() : [...value];
      default: return whole32(leaf, value);
    }
  }

  allowed() {
    return enter(this.p.__r, this.leaf.shared, this.leaf.prop.server);
  }

  touch(how, part, delta) {
    fresh();
    const { p, leaf } = this;
    if (!this.waits) {
      this.waits = true;
      slack.push(this);
    }
    if (p.__r === 0) return;
    views.b[p.__k] |= how;
    after(leaf, p.__r, how, part, leaf.bit, delta);
  }

  set(target, key, value) {
    const { leaf } = this;
    const code = typeof key === 'string' ? key.charCodeAt(0) : 0;
    if (code >= 48 && code < 58) {
      const at = +key;
      const how = this.allowed();
      if (how === 0 || (leaf.many > 0 && at >= leaf.many)) return true;
      const next = this.take(value);
      const delta = typeof next === 'number' ? next - (target[at] ?? 0) : 0;
      if (at > target.length) for (let k = target.length; k < at; k += 1) target[k] = this.take(fillOf(leaf));
      target[at] = next;
      this.touch(how, leaf.many > 0 ? at : 0, delta);
    } else if (key === 'length') {
      if (leaf.many > 0 || value === target.length) return true;
      const how = this.allowed();
      if (how === 0) return true;
      for (let k = target.length; k < value; k += 1) target[k] = this.take(fillOf(leaf));
      target.length = value;
      this.touch(how, 0, 0);
    } else target[key] = value;
    return true;
  }

  deleteProperty(target, key) {
    if (typeof key === 'string' && +key >= 0) return this.leaf.many < 0 && +key >= target.length - 1 ? true : this.set(target, key, fillOf(this.leaf));
    return delete target[key];
  }

  fill(value) {
    const { target, leaf } = this;
    const from = value === null || value === undefined ? [] : typeof value === 'object' && value[Symbol.iterator] ? value : [value];
    const next = Array.from(from, (item) => this.take(item));
    if (leaf.many > 0) while (next.length < leaf.many) next.push(this.take(fillOf(leaf)));
    target.length = leaf.many > 0 ? leaf.many : next.length;
    for (let k = 0; k < target.length; k += 1) target[k] = next[k];
  }

  load() {
    const { target, leaf, p } = this;
    const at = p.__a + leaf.offset;
    for (let k = 0; k < leaf.many; k += 1) target[k] = readElement(leaf, at + k * leaf.size);
  }

  settle() {
    this.waits = false;
    const { target, leaf, p } = this;
    if (p.__r === 0) return;
    const at = p.__a + leaf.offset;
    if (leaf.many > 0) {
      for (let k = 0; k < leaf.many; k += 1) writeElement(leaf, at + k * leaf.size, target[k]);
      soil(at, leaf.words);
      return;
    }
    if (leaf.kind === 'text') {
      views.u[at] = target.length;
      soil(at, 1);
      return;
    }
    const words = target.length * leaf.size;
    if (words > this.room) {
      if (this.room !== 0) release(this.block, this.room);
      this.room = 4;
      while (this.room < words) this.room *= 2;
      this.block = reserve(this.room);
    }
    for (let k = 0; k < target.length; k += 1) writeElement(leaf, this.block + k * leaf.size, target[k]);
    views.u[at] = target.length;
    views.u[at + 1] = this.block;
    soil(at, 2);
    if (words !== 0) soil(this.block, words);
  }

  end() {
    if (this.room !== 0) release(this.block, this.room);
    this.room = 0;
    this.p = GONE;
  }
}

class ThingItems extends Items {
  get(target, key) {
    const value = target[key];
    return typeof value === 'number' && key !== 'length' && rowOf(value) === 0 ? null : value;
  }
}

const GONE = Object.freeze({ __a: 0, __k: 0, __r: 0 });
const FILLS = { vec2: [0, 0], vec3: [0, 0, 0], vec4: [0, 0, 0, 0], quat: [0, 0, 0, 1], color: [1, 0, 0], rotation: [0, 0, 0], position: [0, 0, 0, 0], text: '', bool: false, thing: null, player: null };
const fillOf = (leaf) => (leaf.kind in FILLS ? FILLS[leaf.kind] : leaf.kind === 'enum' ? leaf.values[0] : 0);
const makeItems = (root, leaf) => new (leaf.kind === 'thing' ? ThingItems : Items)(root, leaf);

function itemsOf(root, leaf) {
  if (leaf.many < 0) return lists[views.u[root.__a + leaf.offset + 2]];
  const own = (root.__items ??= new Map());
  let items = own.get(leaf);
  if (items === undefined) {
    own.set(leaf, items = makeItems(root, leaf));
    if (root.__r !== 0) {
      fresh();
      items.load();
    }
  }
  return items;
}

export function openItems(root, leaf) {
  fresh();
  if (root.__r === 0) {
    const none = makeItems(GONE, leaf);
    none.fill([]);
    return none.proxy;
  }
  return itemsOf(root, leaf).proxy;
}

export function settleItems() {
  for (let k = 0; k < slack.length; k += 1) slack[k].settle();
  slack.length = 0;
}

export function listOf(at) {
  const { target, leaf } = lists[views.u[at + 2]];
  if (leaf.kind === 'thing') return target.map((thing) => refOf(leaf, thing));
  if (leaf.kind === 'player') return target.map(numberOf);
  if (leaf.kind === 'enum') return target.map((value) => leaf.places.get(value));
  if (leaf.kind === 'bool') return target.map(Number);
  return target;
}

export function setList(at, field, values) {
  const items = lists[views.u[at + 2]];
  const { leaf } = items;
  let next = Array.from(values);
  if (leaf.kind === 'thing') next = next.map(thingOf);
  else if (leaf.kind === 'enum') next = next.map((value) => leaf.values[value]);
  items.fill(next);
  if (!items.waits) {
    items.waits = true;
    slack.push(items);
  }
}

function assignLeaf(root, leaf, value) {
  const how = enter(root.__r, leaf.shared, leaf.prop.server);
  if (how === 0) return;
  fresh();
  const at = root.__a + leaf.offset;
  let mask = leaf.bit;
  let delta = 0;
  if (leaf.many !== 0) {
    const items = itemsOf(root, leaf);
    items.fill(value);
    if (!items.waits) {
      items.waits = true;
      slack.push(items);
    }
  } else {
    if (leaf.words === 1 && leaf.kind === 'f32') delta = value - views.f[at];
    writeElement(leaf, at, value);
    soil(at, leaf.words);
    if (leaf.prop.isAt) {
      ride(root.__r, views.u[at + 1]);
      mask |= moved(root.__r, at);
    }
  }
  views.b[root.__k] |= how;
  after(leaf, root.__r, how, 0, mask, delta);
}

function assignGroup(root, entry, value) {
  const given = new Map();
  spreadGroup(entry, value, (leaf, its) => given.set(leaf, its));
  for (const leaf of entry.leaves) assignLeaf(root, leaf, given.has(leaf) ? given.get(leaf) : leaf.starts);
}

const isBare = (value) => value === undefined || (value !== null && typeof value === 'object' && Object.getPrototypeOf(value) === Object.prototype && Object.keys(value).length === 0);

function spread(prop, value, visit) {
  if (isBare(value)) return;
  if (prop.leaf !== null) {
    if (value === null && prop.leaf.kind !== 'thing' && prop.leaf.kind !== 'player' && prop.leaf.kind !== 'text') return;
    visit(prop.leaf, value);
  } else if (prop.group !== null) spreadGroup(prop.group, value, visit);
  else {
    if (value === null || typeof value !== 'object') {
      if (value === true || value === null) return;
      throw new TypeError(`${prop.name} is { ${[...prop.entries.keys()].join(', ')} }, not ${JSON.stringify(value)}`);
    }
    for (const name in value) {
      const entry = prop.entries.get(name);
      if (entry === undefined) {
        if (name.startsWith('__') || typeof value[name] === 'function') continue;
        throw new TypeError(`${prop.name} has no field ${name}`);
      }
      if (value[name] === undefined) continue;
      if (entry.leaves) spreadGroup(entry, value[name], visit);
      else visit(entry, value[name]);
    }
  }
}

function numberText(leaf, offset, at) {
  switch (leaf.kind) {
    case 'f32': return `views.f[${at}]`;
    case 'i8': case 'i16': case 'i32': return `views.i[${at}]`;
    case 'bool': return `(views.u[${at}] !== 0)`;
    case 'enum': return `${offset}.values[views.u[${at}]]`;
    case 'text': return `textOf(${at})`;
    case 'time': case 'since': return `timeOf(${at})`;
    case 'player': return `playerAt(views.u[${at}])`;
    case 'thing': return `thingOf(views.u[${at}])`;
    default: return `views.u[${at}]`;
  }
}

function putText(leaf, name, row, at, mark) {
  switch (leaf.kind) {
    case 'f32': return `putFloat(${name}, ${row}, ${at}, ${mark}, 0, value)`;
    case 'time': case 'since': case 'text': return `putSlow(${name}, ${row}, ${at}, ${mark}, 0, value)`;
    default: return `putWord(${name}, ${row}, ${at}, ${mark}, 0, wordFor(${name}, value))`;
  }
}

const tools = { views, things, lens, look, textOf, timeOf, playerAt, thingOf, putFloat, putWord, putSlow, wordFor, openItems, assignLeaf, assignGroup, VIEWS };
const toolNames = Object.keys(tools);
const compile = (args, body) => new Function(...toolNames, ...args, `"use strict"; return ${body}`);
const made = (args, body, ...values) => compile(args, body)(...Object.values(tools), ...values);

function defineLeaf(of, name, leaf) {
  const at = `p.__a + ${leaf.offset}`;
  let get;
  let set;
  if (leaf.many !== 0) {
    get = made(['L'], 'function () { return openItems(this.__p, L); }', leaf);
    set = made(['L'], 'function (value) { assignLeaf(this.__p, L, value); }', leaf);
  } else if (VIEWS[leaf.kind]) {
    get = made(['L'], `function () { return this.__${leaf.at}v ??= new VIEWS.${leaf.kind}(L, ${leaf.offset}, this.__p); }`, leaf);
    set = made(['L'], 'function (value) { assignLeaf(this.__p, L, value); }', leaf);
  } else {
    get = made(['L'], `function () { const p = this.__p; if (views.u.length === 0) look(); return ${numberText(leaf, 'L', at)}; }`, leaf);
    set = made(['L'], `function (value) { const p = this.__p; ${putText(leaf, 'L', 'p.__r', at, 'p.__k')}; }`, leaf);
  }
  shown(of, name, get, set);
}

const GROUP_EXTRAS = {
  thing() { return things[this.__p.__r] || null; },
  player() { return things[this.__p.__r].player; },
  name() { return this.constructor.entry.name || this.constructor.entry.prop.name; },
  index() { return this.constructor.index; },
};

function groupClass(prop, entry) {
  const Group = class extends View {};
  Group.entry = entry;
  Group.index = [...prop.entries.values()].filter((other) => other.group === entry.group).indexOf(entry);
  for (const leaf of entry.leaves) defineLeaf(Group, leaf.part, leaf);
  for (const [name, get] of Object.entries(GROUP_EXTRAS)) if (!entry.leaves.some((leaf) => leaf.part === name)) hidden(Group, name, get);
  return Group;
}

function viewClass(prop) {
  if (prop.leaf !== null) return prop.leaf.many === 0 ? VIEWS[prop.leaf.kind] ?? View : View;
  if (prop.group !== null) return (prop.group.type = groupClass(prop, prop.group));
  const Fields = class extends View {
    toJSON() {
      return Object.fromEntries([...prop.entries.keys()].map((name) => [name, this[name]]));
    }
  };
  Fields.propName = prop.name;
  for (const [name, entry] of prop.entries) {
    if (entry.leaves) {
      const Group = (entry.type = groupClass(prop, entry));
      const key = `__${entry.leaves[0].at}g`;
      shown(Fields, name, made(['Group'], `function () { return this.${key} ??= new Group(null, 0, this.__p); }`, Group), made(['E'], 'function (value) { assignGroup(this.__p, E, value); }', entry));
    } else defineLeaf(Fields, name, entry);
  }
  return Fields;
}

const kept = (prop, row) => prop.pages[row >> 8][row & 255];

function keep(prop, row, view) {
  const page = row >> 8;
  while (prop.pages.length <= page) prop.pages.push(EMPTY_PAGE);
  if (prop.pages[page] === EMPTY_PAGE) {
    if (view === undefined) return;
    prop.pages[page] = new Array(256).fill(undefined);
  }
  prop.pages[page][row & 255] = view;
}

export function rootOf(prop, row) {
  const page = prop.pages[row >> 8];
  const held = page === undefined ? undefined : page[row & 255];
  if (held !== undefined) return held;
  const at = address(prop.id, row);
  if (at === 0) return undefined;
  const view = new prop.View(prop.leaf, 0, null);
  view.__a = at;
  view.__k = markOf(prop, row);
  view.__r = row;
  keep(prop, row, view);
  return view;
}

const heldBy = (thing) => (typeof thing === 'number' && thing !== 0 && (thing & ROW_MASK) === 0 ? passing[thing >>> ROW_BITS] ?? null : null);

function read(thing, prop) {
  const row = rowOf(thing);
  const at = row === 0 ? 0 : address(prop.id, row);
  if (at !== 0) {
    if (prop.plain) return readElement(prop.leaf, at);
    const root = rootOf(prop, row);
    return prop.leaf !== null && prop.leaf.many !== 0 ? openItems(root, prop.leaf) : root;
  }
  const values = state.hand !== null && state.hand.thing === thing ? state.hand.values : null;
  const held = values === null && row === 0 ? heldBy(thing) : null;
  const value = values === null ? held?.get(prop.name) : values.get(prop);
  if (value === undefined && values === null && row !== 0 && prop.name === 'rotation') return unturned(thing, prop, row);
  if (value !== undefined || prop.folder === null) return value;
  const { view, type, inner } = prop.folder;
  for (const other of inner) {
    if (values !== null ? values.has(other) : row === 0 ? held?.has(other.name) : address(other.id, row) !== 0) return view(thing) ?? new type(thing);
  }
  return undefined;
}

function through(thing, name, value) {
  const { on } = lens;
  lens.on = null;
  try {
    return on(thing, name, value(thing));
  } finally {
    lens.on = on;
  }
}

export const open = (thing, prop) => (lens.on === null ? read(thing, prop) : through(thing, prop.name, (its) => read(its, prop)));

function wear(name, get, set) {
  const had = Object.getOwnPropertyDescriptor(Number.prototype, name);
  if (name in Number.prototype && had?.get?.isField !== true) throw new Error(`no property can be named ${String(name)}: every number has that already`);
  get.isField = true;
  const its = { configurable: true, enumerable: false, get, set };
  worn.set(name, its);
  Object.defineProperty(Number.prototype, name, its);
}

class Folder {
  constructor(thing) {
    this.__t = thing;
  }
}

export function folderOf(value, key) {
  if (value instanceof Folder) return { path: value.constructor.path, thing: value.__t };
  const path = value?.constructor?.propName;
  return path !== undefined && value !== null && typeof value === 'object' && value.__r !== 0 && typeof key === 'string' && byName.has(`${path}/${key}`) ? { path, thing: things[value.__r] } : null;
}

export const isNamed = (thing) => rowOf(thing) !== 0 || heldBy(thing) !== null;
export const isSpent = (thing) => ((thing & ROW_MASK) === 0 ? heldBy(thing) === null : generation[thing & ROW_MASK] !== thing >>> ROW_BITS);

function wearExtra(name) {
  const values = new Map();
  const value = (thing) => values.get(thing);
  extras.set(name, values);
  wear(name, function extra() { return lens.on === null ? values.get(this) : through(this, name, value); }, function keepExtra(next) {
    if (!isNamed(this) && !values.has(this)) throw new TypeError(`${String(name)} cannot be written: ${this} is no thing`);
    values.set(this, next);
  });
}

const AXIS_WAYS = [
  ['right', (x, y, z, s) => [1 - 2 * (y * y + z * z), 2 * (x * y + z * s), 2 * (x * z - y * s)]],
  ['up', (x, y, z, s) => [2 * (x * y - z * s), 1 - 2 * (x * x + z * z), 2 * (y * z + x * s)]],
  ['forward', (x, y, z, s) => [-2 * (x * z + y * s), -2 * (y * z - x * s), -(1 - 2 * (x * x + y * y))]],
];

function wearAxis(name, way) {
  const values = new Map(), placed = new Float64Array(7), turn = new Float64Array(4);
  extras.set(name, values);
  wear(name, function axis() {
    const own = values.get(this);
    if (own !== undefined || this.camera === undefined || !worldPlace(rowOf(this), placed)) return own;
    turnOf(turn, placed[5], placed[4], placed[6]);
    return loose('vec3', way(turn[0], turn[1], turn[2], turn[3]));
  }, function keepAxis(next) {
    if (!isNamed(this)) throw new TypeError(`${name} cannot be written: ${this} is no thing`);
    values.set(this, next);
  });
}

const beyond = new Proxy(Object.prototype, {
  get(target, name, reader) {
    return lens.on === null || typeof reader !== 'number' || name in target ? Reflect.get(target, name, reader) : through(reader, name, () => undefined);
  },
  set(target, name, value, writer) {
    if (typeof writer !== 'number' || name in target || !isNamed(writer)) return false;
    wearExtra(name);
    writer[name] = value;
    return true;
  },
});

function forgetExtras(thing) {
  for (const values of extras.values()) values.delete(thing);
}

export const hasExtra = (thing, name) => extras.get(name)?.has(thing) === true;
export const dropExtra = (thing, name) => extras.get(name)?.delete(thing);
export function copyExtras(from, to) {
  for (const values of extras.values()) if (values.has(from)) values.set(to, values.get(from));
}

const setProp = (thing, prop, value) => {
  if (value === undefined) {
    remove(thing, prop);
    return;
  }
  const row = rowOf(thing);
  const root = row === 0 ? undefined : rootOf(prop, row);
  if (root === undefined) {
    give(thing, prop, value);
    return;
  }
  if (prop.leaf !== null) {
    if (value === root) return;
    assignLeaf(root, prop.leaf, isBare(value) || (value === null && prop.plain && !['thing', 'player', 'text'].includes(prop.leaf.kind)) ? prop.leaf.starts : value);
    return;
  }
  if (value === root) return;
  if (prop.group !== null) {
    assignGroup(root, prop.group, value);
    return;
  }
  const given = new Map();
  spread(prop, value, (leaf, its) => given.set(leaf, its));
  const { add } = run;
  for (const leaf of prop.leaves) {
    run.add = add;
    assignLeaf(root, leaf, given.has(leaf) ? given.get(leaf) : leaf.starts);
  }
};

function defineProp(prop) {
  prop.View = viewClass(prop);
  prop.pages = [EMPTY_PAGE];
  prop.log = null;
  prop.laws = null;
  prop.endings = [];
  prop.count = 0;
  prop.uses = new Map();
  prop.folder = null;
  prop.isAt = prop.name === 'at';
  prop.isPlayer = prop.name === 'player';
  prop.stirs = prop.isAt || ['rotation', 'size', 'bone/rest'].includes(prop.name);
  prop.listed = false;
  prop.listedAt = -1;
  prop.listBlock = 0;
  prop.listRoom = 0;
  let get;
  let set;
  if (prop.plain) {
    const { leaf } = prop;
    get = made(['L', 'P', 'open'], `function () {
      const row = this & ${ROW_MASK};
      if (things[row] !== this || lens.on !== null) return open(this, P);
      const nth = row & ${prop.mask};
      let page = views.u[${prop.table} + (row >> ${prop.shift})];
      if (page === undefined) { look(); page = views.u[${prop.table} + (row >> ${prop.shift})]; }
      if (page === 0 || ((views.u[page + (nth >> 5)] >>> (nth & 31)) & 1) === 0) return open(this, P);
      return ${numberText(leaf, 'L', `page + ${prop.head} + nth${prop.stride === 1 ? '' : ` * ${prop.stride}`}`)};
    }`, leaf, prop, open);
    set = made(['L', 'P', 'setProp'], `function (value) {
      const row = this & ${ROW_MASK};
      if (things[row] !== this) { setProp(this, P, value); return; }
      const nth = row & ${prop.mask};
      if (views.u.length === 0) look();
      const page = views.u[${prop.table} + (row >> ${prop.shift})];
      if (page === 0 || value === undefined || value === null || typeof value === 'object' || ((views.u[page + (nth >> 5)] >>> (nth & 31)) & 1) === 0) { setProp(this, P, value); return; }
      ${putText(leaf, 'L', 'row', `page + ${prop.head} + nth * ${prop.stride}`, `(page + ${prop.marks}) * 4 + nth`)};
    }`, leaf, prop, setProp);
  } else {
    const isList = prop.leaf !== null && prop.leaf.many !== 0;
    get = made(['P', 'open'], isList ? 'function () { return open(this, P); }' : `function () {
      const row = this & ${ROW_MASK};
      if (things[row] !== this || lens.on !== null) return open(this, P);
      const page = P.pages[row >> 8];
      const view = page === undefined ? undefined : page[row & 255];
      return view !== undefined ? view : open(this, P);
    }`, prop, open);
    set = made(['P', 'setProp'], 'function (value) { setProp(this, P, value); }', prop, setProp);
  }
  wear(prop.name, get, set);
}

function defineFolders() {
  const tree = new Map();
  for (const prop of props) {
    const parts = prop.name.split('/');
    for (let k = 1; k < parts.length; k += 1) {
      const path = parts.slice(0, k).join('/');
      if (!tree.has(path)) tree.set(path, new Map());
      tree.get(path).set(parts[k], parts.slice(0, k + 1).join('/'));
    }
  }
  const classes = new Map();
  for (const path of [...tree.keys()].sort((a, b) => b.length - a.length)) {
    const Sub = class extends Folder {};
    Sub.path = path;
    classes.set(path, Sub);
    folders.set(path, tree.get(path));
    for (const [name, to] of tree.get(path)) {
      const inner = classes.get(to);
      if (byName.has(to)) shown(Sub, name, new Function(`return this.__t[${JSON.stringify(to)}];`), new Function('value', `this.__t[${JSON.stringify(to)}] = value;`));
      else shown(Sub, name, function sub() { return new inner(this.__t); }, function all(value) { assignFolder(this.__t, to, value); });
    }
  }
  for (const [path, Sub] of classes) {
    const prop = byName.get(path);
    const pages = [];
    const view = (thing) => {
      const row = rowOf(thing);
      if (row === 0) return thing >= ROWS ? new Sub(thing) : undefined;
      const page = (pages[row >> 8] ??= new Array(256).fill(undefined));
      const held = page[row & 255];
      if (held !== undefined && held.__t === thing) return held;
      return (page[row & 255] = new Sub(thing));
    };
    if (prop !== undefined) {
      prop.folder = { view, type: Sub, inner: props.filter((other) => other.name.startsWith(`${path}/`)) };
      if (prop.plain || prop.View === View || Object.values(VIEWS).includes(prop.View)) continue;
      for (const [name, to] of tree.get(path)) {
        if (prop.entries.has(name) || !byName.has(to)) continue;
        hidden(prop.View, name, function sub() { return things[this.__p.__r][to]; }, function all(value) { const thing = things[this.__p.__r]; if (thing !== 0) thing[to] = value; });
      }
      continue;
    }
    wear(path, function folder() { return lens.on === null ? view(this) : through(this, path, view); }, function all(value) { assignFolder(this, path, value); });
  }
}

function assignFolder(thing, path, value) {
  const inner = folders.get(path);
  if (value === null || typeof value !== 'object') throw new TypeError(`${path} is a folder of properties: ${[...inner.keys()].join(', ')}`);
  for (const name in value) {
    const to = inner.get(name);
    if (to === undefined) throw new TypeError(`no file is named ${path}/${name}`);
    thing[to] = value[name];
  }
}

let atProp = null;

export function begin(properties, types, wasm) {
  setEngine(wasm ?? plain());
  for (const [name, its] of worn) if (Object.getOwnPropertyDescriptor(Number.prototype, name)?.get === its.get) delete Number.prototype[name];
  worn.clear();
  extras.clear();
  lens.on = null;
  Object.setPrototypeOf(Number.prototype, beyond);
  props.length = 0;
  propsOn.length = 0;
  byName.clear();
  folders.clear();
  typedLeaves.clear();
  things.fill(0);
  Object.assign(state, { net: null, hand: null, high: 1, alive: 0, tick: 0, now: 0, scale: 1, epoch: 0, players: null, changes: 0 });
  own.fill(0);
  perPlayerRow.fill(0);
  hiddenRow.fill(0);
  groupRow.fill(0);
  cellRow.fill(0);
  carrierRow.fill(0);
  generation.fill(state.age);
  lasting.fill(0);
  passing.fill(null);
  passed = state.age;
  riders.clear();
  keyRow.clear();
  perBlocks.clear();
  texts.length = 1;
  spareTexts.length = 0;
  lists.length = 1;
  spareLists.length = 0;
  blocks.clear();
  spareRows = [];
  spareAt = 0;
  cooling.length = 0;
  slack.length = 0;
  events.length = 0;
  makings = [];
  births = 0;
  plan = layOut(properties, types);
  bump = plan.words;
  engine.memory_begin(Math.max(plan.words * 2, 1 << 21));
  look();
  if (!engine.memory_define(plan.told, plan.names)) throw new Error('crates/spawn read another layout of the properties than core/layout.mjs wrote');
  look();
  for (const prop of plan.props) {
    props.push(prop);
    byName.set(prop.name, prop);
  }
  for (const prop of props) {
    defineProp(prop);
    prop.fields = prop.leaves;
    for (const entry of prop.entries.values()) {
      if (!entry.leaves) continue;
      if (!typedLeaves.has(entry.group)) typedLeaves.set(entry.group, []);
      typedLeaves.get(entry.group).push(entry);
    }
  }
  atProp = byName.get('at') ?? null;
  defineFolders();
  if (byName.has('camera')) for (const [name, way] of AXIS_WAYS) if (!byName.has(name) && !(name in Number.prototype)) wearAxis(name, way);
  for (const prop of props) {
    prop.template = new Uint32Array(prop.stride);
    prop.owns = prop.leaves.filter((leaf) => leaf.many < 0 || leaf.kind === 'text');
    const at = plan.nowhere;
    views.u.fill(0, at, at + prop.stride);
    for (const leaf of prop.leaves) {
      if (leaf.many < 0 || leaf.kind === 'text') continue;
      try {
        if (leaf.many === 0) writeElement(leaf, at + leaf.offset, leaf.starts);
        else {
          const said = typeof leaf.starts === 'object' && leaf.starts !== null ? [...leaf.starts] : [];
          for (let k = 0; k < leaf.many; k += 1) writeElement(leaf, at + leaf.offset + k * leaf.size, said[k] ?? fillOf(leaf));
        }
      } catch (error) {
        throw new Error(`${prop.path}: its start does not fit its schema: ${error.message}`);
      }
    }
    prop.template.set(views.u.subarray(at, at + prop.stride));
    prop.timed = prop.leaves.filter((leaf) => (leaf.kind === 'time' || leaf.kind === 'since') && leaf.many === 0 && leaf.starts !== 0);
    views.u.fill(0, at, at + prop.stride);
  }
}

export const planned = () => plan;
export const groupsOf = (type) => typedLeaves.get(type) ?? [];
export const isType = (type) => typedLeaves.has(type);

const EDGES = ['pressed', 'released'];
const covered = [];

export function coverEdges() {
  covered.length = 0;
  for (const { prop, leaves } of groupsOf('button')) {
    for (const leaf of leaves) {
      if (!EDGES.includes(leaf.part)) continue;
      eachRow(prop, (row) => {
        const at = address(prop.id, row) + leaf.offset;
        if (views.u[at] === 0) return;
        covered.push({ prop, leaf, thing: things[row], word: views.u[at] });
        views.u[at] = 0;
      });
    }
  }
}

export function uncoverEdges() {
  for (const { prop, leaf, thing, word } of covered) {
    const from = address(prop.id, thing & ROW_MASK);
    if (from !== 0 && things[thing & ROW_MASK] === thing && views.u[from + leaf.offset] === 0) views.u[from + leaf.offset] = word;
  }
  covered.length = 0;
}

const propsOn = [];

function place(prop, row) {
  const entry = prop.table + (row >> prop.shift);
  let page = views.u[entry];
  if (page === 0) {
    page = reserve(prop.page);
    views.u[entry] = page;
    views.d[entry >> 6] = 1;
  }
  const nth = row & prop.mask;
  views.u[page + (nth >> 5)] |= 1 << (nth & 31);
  views.d[(page + (nth >> 5)) >> 6] = 1;
  const nthPage = row >> prop.shift;
  prop.uses.set(nthPage, (prop.uses.get(nthPage) ?? 0) + 1);
  prop.count += 1;
  (propsOn[row] ??= []).push(prop.id);
  views.s[SIDE.VERSIONS + prop.id] += 1;
  state.changes += 1;
  return page + prop.head + nth * prop.stride;
}

function ownItems(prop, row, at) {
  for (const leaf of prop.owns) {
    if (leaf.many < 0) {
      const slot = spareLists.length !== 0 ? spareLists.pop() : lists.length;
      const root = rootOf(prop, row);
      const items = makeItems(root, leaf);
      lists[slot] = items;
      views.u[at + leaf.offset + 2] = slot;
      items.fill(leaf.starts);
      if (items.target.length !== 0) {
        items.waits = true;
        slack.push(items);
      }
    } else if (leaf.many > 0) for (let k = 0; k < leaf.many; k += 1) setText(at + leaf.offset + k, leaf.starts?.[k] ?? '');
    else setText(at + leaf.offset, leaf.starts);
  }
}

function add(row, prop, value, how) {
  const at = place(prop, row);
  views.u.set(prop.template, at);
  for (const leaf of prop.timed) setTime(at + leaf.offset, leaf.starts);
  if (prop.owns.length !== 0) ownItems(prop, row, at);
  if (value !== undefined) {
    spread(prop, value, (leaf, its) => {
      if (leaf.many === 0) writeElement(leaf, at + leaf.offset, its);
      else if (leaf.many < 0) {
        const items = lists[views.u[at + leaf.offset + 2]];
        items.fill(its);
        if (!items.waits) {
          items.waits = true;
          slack.push(items);
        }
      } else {
        const said = typeof its === 'object' && its !== null ? [...its] : [its];
        for (let k = 0; k < leaf.many; k += 1) writeElement(leaf, at + leaf.offset + k * leaf.size, said[k] ?? fillOf(leaf));
      }
    });
  }
  soil(at, prop.stride);
  views.b[markOf(prop, row)] = how;
  if (prop.isAt) {
    ride(row, views.u[at + 1]);
    moved(row, at);
  }
  if (prop.stirs) stir(row);
  if (prop.log !== null) prop.log.note(row, WHOLE);
  if (prop.laws !== null) prop.laws.note(row, WHOLE);
  if (!prop.local && own[row] === 0 && how & (MARK.sync | LAID)) events.push(1, prop.id, row);
}

function need(row, prop, how) {
  for (const name of prop.requires) {
    const other = byName.get(name);
    if (other === undefined) throw new Error(`${prop.path} requires ${name}, and no file is named so`);
    if (address(other.id, row) !== 0) continue;
    add(row, other, undefined, how);
    need(row, other, how);
  }
}

export function give(thing, prop, value) {
  const row = rowOf(thing);
  if (row === 0) {
    const held = heldBy(thing);
    if (held !== null) pass(held, prop.name, value);
    return;
  }
  const how = enter(row, !prop.local, prop.server);
  if (how === 0) return;
  fresh();
  add(row, prop, value, how & (EVERY | LAID));
  need(row, prop, how & (EVERY | LAID));
}

function unturned(thing, prop, row) {
  if (atProp === null || address(atProp.id, row) === 0) return undefined;
  give(thing, prop, [0, 0, 0]);
  return address(prop.id, row) !== 0 ? rootOf(prop, row) : loose('rotation', [0, 0, 0]);
}

const loose = (kind, value) => {
  if (value === null || typeof value !== 'object') return value;
  if (kind === 'position') {
    const [from, x = 0, y = 0, z = 0] = value;
    const parent = rowOf(from) === 0 ? null : from;
    const out = [from, x, y, z];
    return Object.assign(out, { space: parent === null ? from : parent.at?.space ?? 0, parent, x, y, z });
  }
  const names = kind === 'color' ? HUES : AXES;
  const out = [...value];
  for (let k = 0; k < out.length; k += 1) out[names[k]] = out[k];
  return out;
};

const looseLeaf = (leaf, value) => (leaf.many !== 0 ? [...(value ?? [])] : VIEWS[leaf.kind] ? loose(leaf.kind, typeof value === 'object' && value !== null && !value[Symbol.iterator] ? (leaf.kind === 'position' ? [value.parent ?? value.space, value.x, value.y, value.z] : (leaf.kind === 'color' ? HUES : AXES).slice(0, leaf.size === 7 ? 3 : leaf.size).map((name) => value[name] ?? 0)) : value) : leaf.kind === 'key' && typeof value !== 'number' ? wordFor(leaf, value) : value);

function looseProp(prop, valueOf) {
  if (prop.leaf !== null) return looseLeaf(prop.leaf, valueOf(prop.leaf));
  const out = {};
  for (const [name, entry] of prop.group !== null ? [['', prop.group]] : prop.entries) {
    if (!entry.leaves) out[name] = looseLeaf(entry, valueOf(entry));
    else {
      const into = name === '' ? out : (out[name] = {});
      for (const leaf of entry.leaves) into[leaf.part] = looseLeaf(leaf, valueOf(leaf));
    }
  }
  return out;
}

export function copyOf(prop, row) {
  const root = rootOf(prop, row);
  return looseProp(prop, (leaf) => (leaf.many !== 0 ? itemsOf(root, leaf).target : readElement(leaf, root.__a + leaf.offset)));
}

function pass(held, name, value) {
  const prop = byName.get(name);
  if (prop === undefined) {
    if (folders.has(name)) for (const inner in value) pass(held, folders.get(name).get(inner), value[inner]);
    return;
  }
  const given = new Map();
  if (value !== undefined) spread(prop, value, (leaf, its) => given.set(leaf, its));
  held.set(name, looseProp(prop, (leaf) => (given.has(leaf) ? given.get(leaf) : leaf.starts)));
  for (const other of prop.requires) if (!held.has(other)) pass(held, other, undefined);
}

export function throwaway(values) {
  passed = passed % (GENERATIONS - 1) + 1;
  const held = new Map();
  const thing = passed << ROW_BITS;
  forgetExtras(thing);
  passing[passed] = held;
  for (const name in values) {
    if (values[name] === undefined) continue;
    if (byName.has(name) || folders.has(name)) pass(held, name, values[name]);
    else thing[name] = values[name];
  }
  return thing;
}

export const holds = (thing, name) => heldBy(thing)?.has(name) === true;
export const unhold = (thing, name) => heldBy(thing)?.delete(name);

function clear(prop, row) {
  const at = address(prop.id, row);
  const page = views.u[prop.table + (row >> prop.shift)];
  for (const leaf of prop.owns) {
    if (leaf.many < 0) {
      const slot = views.u[at + leaf.offset + 2];
      lists[slot].end();
      lists[slot] = null;
      spareLists.push(slot);
    } else for (let k = 0; k < (leaf.many || 1); k += 1) freeText(at + leaf.offset + k);
  }
  const view = row >> 8 < prop.pages.length ? kept(prop, row) : undefined;
  if (view !== undefined) {
    view.__a = plan.nowhere;
    view.__k = plan.nowhereMark;
    view.__r = 0;
    keep(prop, row, undefined);
  }
  views.u.fill(0, at, at + prop.stride);
  views.b[markOf(prop, row)] = 0;
  soil(at, prop.stride);
  const nth = row & prop.mask;
  views.u[page + (nth >> 5)] &= ~(1 << (nth & 31));
  views.d[(page + (nth >> 5)) >> 6] = 1;
  const nthPage = row >> prop.shift;
  const uses = prop.uses.get(nthPage) - 1;
  if (uses === 0) {
    prop.uses.delete(nthPage);
    views.u[prop.table + nthPage] = 0;
    views.d[(prop.table + nthPage) >> 6] = 1;
    release(page, prop.page);
  } else prop.uses.set(nthPage, uses);
  prop.count -= 1;
  const held = propsOn[row], nthHeld = held.indexOf(prop.id);
  held[nthHeld] = held[held.length - 1];
  held.pop();
  views.s[SIDE.VERSIONS + prop.id] += 1;
  state.changes += 1;
  if (prop.isAt) {
    ride(row, 0);
    cellRow[row] = 0;
  }
  if (prop.stirs) stir(row);
}

export class Ending {
  constructor(names) {
    this.props = names;
    this.log = [];
    this.first = 0;
    this.readers = new Set();
    for (const prop of names) prop.endings.push(this);
  }

  get end() {
    return this.first + this.log.length;
  }

  note(thing, row) {
    for (const prop of this.props) if (address(prop.id, row) === 0) return;
    const values = new Map();
    for (const prop of this.props) values.set(prop, copyOf(prop, row));
    this.log.push({ thing, values, near: props.filter((prop) => address(prop.id, row) !== 0) });
    if (this.log.length > LOG_LEAST) this.trim();
  }

  trim() {
    let least = this.first + this.log.length;
    for (const reader of this.readers) least = Math.min(least, reader.at);
    if (this.log.length > LOG_LEAST * 4) least = Math.max(least, this.first + LOG_LEAST);
    this.log.splice(0, least - this.first);
    this.first = least;
  }
}

function drop(thing, row, prop, told) {
  for (const ending of prop.endings) ending.note(thing, row);
  clear(prop, row);
  if (told && !prop.local && own[row] === 0) events.push(2, prop.id, row);
}

export function remove(thing, prop) {
  const row = rowOf(thing);
  if (row === 0 || address(prop.id, row) === 0) return;
  const how = enter(row, !prop.local, prop.server);
  if (how === 0) return;
  drop(thing, row, prop, (how & (MARK.sync | LAID)) !== 0);
}

function rowFor() {
  const spare = spareRows.length - spareAt;
  if (spare > SPARE_LEAST || (spare !== 0 && state.high >= ROWS)) {
    const row = spareRows[spareAt];
    spareAt += 1;
    if (spareAt === 4096) {
      spareRows = spareRows.slice(spareAt);
      spareAt = 0;
    }
    return row;
  }
  if (state.high >= ROWS) throw new Error(`there are ${ROWS - 1} things, the most a world holds`);
  const row = state.high;
  state.high += 1;
  views.s[SIDE.HIGH] = state.high;
  if (state.net !== null) state.net.grow(state.high);
  return row;
}

export const keepRow = (thing) => { lasting[thing & ROW_MASK] = 1; };

export function make(local, origin, tell, again = 0) {
  fresh();
  const row = again === 0 ? rowFor() : again & ROW_MASK;
  if (again === 0) {
    forgetExtras(row | generation[row] << ROW_BITS);
    generation[row] = generation[row] % (GENERATIONS - 1) + 1;
  }
  const thing = row | generation[row] << ROW_BITS;
  things[row] = thing;
  views.u[plan.handles + row] = thing;
  views.d[(plan.handles + row) >> 6] = 1;
  own[row] = local ? 1 : 0;
  perPlayerRow[row] = 0;
  groupRow[row] = local ? 0 : 1;
  born[row] = births += 1;
  state.alive += 1;
  state.changes += 1;
  if (!local && tell) {
    events.push(3, 0, row);
    if (state.net !== null) state.net.made(row, origin ?? undefined);
  }
  return thing;
}

export function fillThing(thing, values, how) {
  const row = rowOf(thing);
  const put = (name, value) => {
    const prop = byName.get(name);
    if (prop !== undefined) {
      if (value !== undefined) {
        if (address(prop.id, row) !== 0) throw new Error(`${name} is given twice to one thing`);
        add(row, prop, value, how);
      }
    } else if (folders.has(name)) {
      const inner = folders.get(name);
      if (value === null || typeof value !== 'object') throw new TypeError(`${name} is a folder of properties: ${[...inner.keys()].join(', ')}`);
      for (const part in value) {
        if (!inner.has(part)) throw new TypeError(`no file is named ${name}/${part}`);
        put(inner.get(part), value[part]);
      }
    } else if (value !== undefined) thing[name] = value;
  };
  for (const name in values) put(name, values[name]);
  for (const name in values) {
    const prop = byName.get(name);
    if (prop !== undefined && prop.requires.length !== 0 && values[name] !== undefined) need(row, prop, how);
    else if (prop === undefined && folders.has(name)) for (const part in values[name]) if (byName.has(folders.get(name).get(part))) need(row, byName.get(folders.get(name).get(part)), how);
  }
  return thing;
}

export function isLocal(values) {
  for (const name in values) {
    if (values[name] === undefined) continue;
    const prop = byName.get(name);
    if (prop !== undefined) {
      if (prop.local) return true;
    } else if (folders.has(name) && values[name] !== null && typeof values[name] === 'object') {
      for (const part in values[name]) if (byName.get(folders.get(name).get(part))?.local) return true;
    }
  }
  return false;
}

export function finish(thing, told) {
  const row = rowOf(thing);
  if (row === 0) return;
  fresh();
  for (const prop of props) if (address(prop.id, row) !== 0) for (const ending of prop.endings) if (ending.props[0] === prop) ending.note(thing, row);
  for (const prop of props) if (address(prop.id, row) !== 0) clear(prop, row);
  views.u[plan.handles + row] = 0;
  views.d[(plan.handles + row) >> 6] = 1;
  stir(row);
  things[row] = 0;
  state.alive -= 1;
  state.changes += 1;
  keyRow.delete(row);
  hiddenRow[row] = 0;
  if (own[row] === 0 && told) events.push(4, 0, row);
  cooling.push(row);
  if (state.onEnd !== null) state.onEnd(thing, row);
}

export const mayEnd = (thing) => enter(rowOf(thing), true) !== 0;

export function rest() {
  if (state.net === null) events.length = 0;
  for (const row of cooling) {
    if (lasting[row] === 1) continue;
    if (pendingRow(row)) makings.push(row);
    else spareRows.push(row);
  }
  cooling.length = 0;
  if (makings.length !== 0) cooling.push(...makings.splice(0));
}

const pendingRow = (row) => {
  for (let k = 0; k < events.length; k += 3) if (events[k + 2] === row) return true;
  return false;
};

export function eachRow(prop, visit) {
  const { u } = views;
  for (let first = 0; first < state.high; first += prop.mask + 1) {
    const page = u[prop.table + (first >> prop.shift)];
    if (page === 0) continue;
    for (let word = 0; word < prop.head; word += 1) {
      let bits = u[page + word];
      while (bits !== 0) {
        const bit = 31 - Math.clz32(bits & -bits);
        visit(first + word * 32 + bit);
        bits &= bits - 1;
      }
    }
  }
}

export function eachMark(prop, reader, visit) {
  const bits = reader * 0x01010101;
  for (let first = 0; first < state.high; first += prop.mask + 1) {
    const page = views.u[prop.table + (first >> prop.shift)];
    if (page === 0) continue;
    const from = page + prop.marks;
    const words = (prop.mask + 1) >> 2;
    for (let word = 0; word < words; word += 1) {
      const set = views.u[from + word] & bits;
      if (set === 0) continue;
      views.u[from + word] &= ~bits;
      for (let byte = 0; byte < 4; byte += 1) if (set & (reader << (byte * 8))) visit(first + word * 4 + byte);
    }
  }
}

export function drain(visit) {
  fresh();
  hearEngine();
  settleItems();
  const told = events.splice(0);
  for (let k = 0; k < told.length; k += 3) visit(told[k], told[k + 1], told[k + 2]);
  for (const prop of props) {
    if (prop.local) continue;
    eachMark(prop, MARK.sync, (row) => {
      if (own[row] === 0) visit(0, prop.id, row);
    });
  }
}

export function hearEngine() {
  for (let count = engine.memory_tell(); count > 0; count = engine.memory_tell()) {
    look();
    for (let k = 0; k < count; k += 1) {
      const id = views.s[SIDE.FOUND + k * 2];
      const row = views.s[SIDE.FOUND + k * 2 + 1];
      if (address(id, row) !== 0) heard(props[id], row, WHOLE & ~CROSSED);
    }
  }
  look();
}

function heard(prop, row, mask) {
  const at = address(prop.id, row);
  let bits = mask;
  if (prop.isAt) {
    ride(row, views.u[at + 1]);
    bits |= moved(row, at);
  }
  if (prop.log !== null) prop.log.note(row, bits);
  if (prop.isPlayer) state.changes += 1;
}

export function wrote(id, row) {
  const prop = props[id];
  const at = address(id, row);
  if (at === 0) return;
  for (const leaf of prop.leaves) if (leaf.kind === 'rotation' && leaf.many === 0) writeTurn(at + leaf.offset);
  const root = row >> 8 < prop.pages.length ? kept(prop, row) : undefined;
  if (root?.__items !== undefined) for (const items of root.__items.values()) items.load();
  views.b[markOf(prop, row)] |= QUIET;
  soil(at, prop.stride);
  if (prop.stirs) stir(row);
  heard(prop, row, WHOLE & ~CROSSED);
}

export const perBlocks = new Map();
export const perOf = (block) => perBlocks.get(block) ?? null;

export function asPer(row, block) {
  const its = perOf(block);
  if (its === null) throw new RangeError(`no block ${block} has one for each player`);
  perPlayerRow[row] = 1;
  keyRow.set(row, its.key);
}

export function makeThing(block) {
  const row = make(false, null, false) & ROW_MASK;
  if (block !== undefined) asPer(row, block);
  return row;
}

export function emptyThing(thing) {
  const row = rowOf(thing);
  for (const prop of props) if (!prop.local && !prop.isPlayer && address(prop.id, row) !== 0) drop(thing, row, prop, true);
}
export const attach = (id, row) => {
  if (address(id, row) === 0) {
    add(row, props[id], undefined, QUIET);
    need(row, props[id], QUIET);
  }
};
export const detach = (id, row) => {
  if (address(id, row) !== 0) drop(things[row], row, props[id], false);
};
export const end = (row) => {
  if (things[row] !== 0) finish(things[row], false);
};
export const rows = () => state.high;
export const now = () => state.now;
export const scale = () => state.scale;
export const setScale = (value) => { state.scale = value; };
export const told = (prop, row) => heard(prop, row, WHOLE & ~CROSSED);
export const alive = (row) => things[row] !== 0;
export const keyOf = (row) => keyRow.get(row) ?? null;
export const setKey = (row, key) => keyRow.set(row, key);
export const rowOfThing = (thing) => {
  const row = rowOf(thing);
  return row === 0 ? -2 : own[row] === 1 ? -1 : row;
};
export const restart = (keeps) => state.onRestart?.(keeps);

export function count(group, most = Infinity) {
  let found = 0;
  for (let row = 1; row < state.high && found < most; row += 1) if (things[row] && groupRow[row] === group) found += 1;
  return found;
}

export function shiftClock(seconds) {
  state.now += seconds;
  if (Math.abs(state.now - state.epoch) > 4096 || state.now < state.epoch) rebase();
}

function rebase() {
  state.epoch = Math.max(0, Math.floor(state.now / 1024) * 1024 - 1024);
  for (const prop of props) {
    const timed = prop.leaves.filter((leaf) => leaf.kind === 'time' || leaf.kind === 'since');
    if (timed.length === 0) continue;
    eachRow(prop, (row) => {
      const at = address(prop.id, row);
      for (const leaf of timed) if (leaf.many >= 0) for (let k = 0; k < (leaf.many || 1); k += 1) setTime(at + leaf.offset + k * 3, timeOf(at + leaf.offset + k * 3));
      soil(at, prop.stride);
    });
  }
}

export function copyTo(prop, from, to) {
  const give = (leaf) => {
    const root = rootOf(prop, from);
    return leaf.many !== 0 ? itemsOf(root, leaf).target.slice() : readElement(leaf, root.__a + leaf.offset);
  };
  const values = prop.leaves.map((leaf) => [leaf, give(leaf)]);
  if (address(prop.id, to) === 0) add(to, prop, undefined, EVERY);
  const root = rootOf(prop, to);
  const { rule } = run;
  for (const [leaf, value] of values) {
    run.rule = 2;
    assignLeaf(root, leaf, value);
  }
  run.rule = rule;
}

const NO_PROPS = [];

export function takeMark(row, reader) {
  let found = false;
  for (const id of propsOn[row] ?? NO_PROPS) {
    const prop = props[id];
    if (address(id, row) === 0) continue;
    const mark = markOf(prop, row);
    if ((views.b[mark] & reader) === 0) continue;
    found = true;
    views.b[mark] &= ~reader;
  }
  return found;
}

export const isFilled = (row) => props.some((prop) => address(prop.id, row) !== 0);

export const hiddenRow = new Uint8Array(ROWS);
export function hide(row, by) {
  hiddenRow[row] += by;
  state.changes += 1;
  state.onHide?.(row, hiddenRow[row] !== 0);
}

export function identityOf(row) {
  const from = state.net?.replica;
  if (from?.alive?.[row]) return [from.ida[row], from.idn[row]];
  return [own[row], born[row]];
}

export function isBefore(row, other) {
  const first = keyRow.has(row);
  if (first !== keyRow.has(other)) return first;
  const from = state.net?.replica;
  if (from?.alive?.[row] && from.alive[other]) return from.ida[row] === from.ida[other] ? from.idn[row] < from.idn[other] : from.ida[row] < from.ida[other];
  return own[row] === own[other] ? born[row] < born[other] : own[row] < own[other];
}

const quarter = [0, 0, 0, 1];
const spun = [0, 0, 0];

function spin(q, x, y, z) {
  const tx = 2 * (q[1] * z - q[2] * y);
  const ty = 2 * (q[2] * x - q[0] * z);
  const tz = 2 * (q[0] * y - q[1] * x);
  spun[0] = x + q[3] * tx + q[1] * tz - q[2] * ty;
  spun[1] = y + q[3] * ty + q[2] * tx - q[0] * tz;
  spun[2] = z + q[3] * tz + q[0] * ty - q[1] * tx;
}

function ridden(handle, spot, out, hasTurn) {
  let parent = handle;
  let [x, y, z] = spot;
  let space = 0;
  const turnProp = byName.get('rotation');
  const restProp = byName.get('bone/rest');
  let [a, b, c, d] = hasTurn;
  for (let k = 0; parent !== 0; k += 1) {
    if (k === 64) return false;
    const row = parent & ROW_MASK;
    if (views.u[plan.handles + row] !== parent) return false;
    const at = address(atProp.id, row);
    if (at === 0) return false;
    const { f, i, u } = views;
    const by = turnProp === undefined ? 0 : address(turnProp.id, row);
    if (by === 0) {
      quarter[0] = quarter[1] = quarter[2] = 0;
      quarter[3] = 1;
    } else for (let n = 0; n < 4; n += 1) quarter[n] = f[by + 3 + n];
    spin(quarter, x, y, z);
    x = i[at + 2] * CELL + f[at + 5] + spun[0];
    y = i[at + 3] * CELL + f[at + 6] + spun[1];
    z = i[at + 4] * CELL + f[at + 7] + spun[2];
    const rest = restProp === undefined ? 0 : address(restProp.id, row);
    if (rest !== 0) {
      x += f[rest];
      y += f[rest + 1];
      z += f[rest + 2];
    }
    const [p, q, r, s] = quarter;
    [a, b, c, d] = [s * a + p * d + q * c - r * b, s * b - p * c + q * d + r * a, s * c + p * b - q * a + r * d, s * d - p * a - q * b - r * c];
    space = u[at];
    parent = u[at + 1];
  }
  out[0] = space;
  out[1] = x;
  out[2] = y;
  out[3] = z;
  if (out.length > 4) {
    anglesOf(angles, a, b, c, d);
    out[4] = angles[1];
    out[5] = angles[0];
    out[6] = angles[2];
  }
  return true;
}

export function worldPlace(row, out) {
  if (atProp === null) return false;
  const at = address(atProp.id, row);
  if (at === 0) return false;
  const { f, i, u } = views;
  let x = i[at + 2] * CELL + f[at + 5];
  let y = i[at + 3] * CELL + f[at + 6];
  let z = i[at + 4] * CELL + f[at + 7];
  const restProp = byName.get('bone/rest');
  const rest = restProp === undefined ? 0 : address(restProp.id, row);
  if (rest !== 0) {
    x += f[rest];
    y += f[rest + 1];
    z += f[rest + 2];
  }
  const turnProp = byName.get('rotation');
  const by = turnProp === undefined ? 0 : address(turnProp.id, row);
  if (u[at + 1] === 0) {
    out[0] = u[at];
    out[1] = x;
    out[2] = y;
    out[3] = z;
    if (out.length > 4) {
      out[4] = by === 0 ? 0 : f[by + 1];
      out[5] = by === 0 ? 0 : f[by];
      out[6] = by === 0 ? 0 : f[by + 2];
    }
  } else if (!ridden(u[at + 1], [x, y, z], out, by === 0 ? [0, 0, 0, 1] : [f[by + 3], f[by + 4], f[by + 5], f[by + 6]])) return false;
  const from = byName.get('sight/from');
  const led = from === undefined ? 0 : address(from.id, row);
  if (led === 0 || u[led] === 0) return true;
  const its = (name) => led + from.entries.get(name).offset;
  const turning = f[its('turn')];
  const [sine, cosine] = [Math.sin(turning), Math.cos(turning)];
  const [wx, wy, wz] = [out[1], out[2], out[3]];
  out[0] = u[led];
  out[1] = cosine * wx + sine * wz + f[its('by')] + f[its('rest')];
  out[2] = wy + f[its('by') + 1] + f[its('rest') + 1];
  out[3] = cosine * wz - sine * wx + f[its('by') + 2] + f[its('rest') + 2];
  if (out.length > 4) out[4] += turning;
  return true;
}

export function placeFrom(value, out) {
  const [from, x = 0, y = 0, z = 0] = value;
  return rowOf(from) !== 0 && atProp !== null && ridden(from, [x, y, z], out, [0, 0, 0, 1]);
}

export function settleLists() {
  settleItems();
  for (const prop of props) {
    if (!prop.listed) continue;
    const version = views.s[SIDE.VERSIONS + prop.id];
    if (prop.listedAt === version) continue;
    prop.listedAt = version;
    if (prop.count + 1 > prop.listRoom) {
      if (prop.listRoom !== 0) release(prop.listBlock, prop.listRoom);
      prop.listRoom = 16;
      while (prop.listRoom < prop.count + 1) prop.listRoom *= 2;
      prop.listBlock = reserve(prop.listRoom);
    }
    let at = prop.listBlock;
    views.u[at] = prop.count;
    eachRow(prop, (row) => {
      at += 1;
      views.u[at] = row;
    });
    soil(prop.listBlock, prop.count + 1);
    views.u[plan.lists + prop.id] = prop.listBlock;
    soil(plan.lists + prop.id, 1);
  }
}

export const versionOf = (prop) => views.s[SIDE.VERSIONS + prop.id];
export { SIDE };
