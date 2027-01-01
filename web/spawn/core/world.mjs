import { engine } from './engine.mjs';
import { CELL } from './layout.mjs';
import * as memory from './memory.mjs';
import { again } from '../device/again.mjs';
import { MARK, MASK, props, byName, state, things, views, SIDE } from './memory.mjs';
import { run, top } from './run.mjs';

export { Date, zone } from './date.mjs';
export { rowOf, thingAt as thingOf } from './memory.mjs';
export { wgslOf } from './wgsl.mjs';

const { rowOf } = memory;
const NONE = Object.freeze([]);
const BUDGET_MS = 4;
const FARTHEST_RIDE = 32;

export const world = { given: null, onAsked: null, scopes: new Map(), files: new Map(), modules: new Map(), later: [], coming: 0, cameAt: 0, news: 0, fault: (error, where) => { throw Object.assign(error instanceof Error ? error : new Error(String(error)), { where }); }, seconds: 0, ticking: false };

const isGame = (path) => world.modules.get(path)?.facts.game === true;

const sitesOf = new Map();
let hearing = null;

function meet(site) {
  if (!site.listed) {
    site.listed = true;
    const own = sitesOf.get(site.path);
    if (own === undefined) sitesOf.set(site.path, [site]);
    else own.push(site);
  }
  if (hearing !== null) hearing.sites.add(site);
}

const alike = (a, b) => {
  if (a.length !== b.length) return false;
  for (let k = 0; k < a.length; k += 1) if (a[k] !== b[k]) return false;
  return true;
};

const byRoom = () => state.net.isHost;
const isRooms = (item) => typeof item === 'string' && byName.get(item.split('.')[0])?.server === true;

function askedOf(site, given, make) {
  let { asked } = site;
  if (asked === null || !alike(asked.given, given)) {
    const key = given.map((item) => (item !== null && typeof item === 'object' ? JSON.stringify(item) : String(item))).join('\n');
    site.others ??= new Map();
    asked = site.others.get(key);
    if (asked === undefined) {
      asked = make(site, given);
      asked.given = given.slice();
      if (state.net?.withAuthority && given.some(isRooms)) state.net.withAuthority(asked, byRoom);
      site.others.set(key, asked);
    }
    site.asked = asked;
  }
  meet(site);
  return asked;
}

function propNamed(site, name) {
  const prop = byName.get(name);
  if (prop !== undefined) return prop;
  if (!isGame(site.path) || world.given?.absent?.[name]?.known) return null;
  throw new Error(`${site}: no file is named ${name}`);
}

const scopeOf = (site) => {
  const folder = world.scopes.get(site.path);
  return folder === undefined ? null : props.filter((prop) => prop.name.startsWith(`${folder}/`));
};

function condition(site, given) {
  const withs = [];
  const nots = [];
  let lacks = false;
  for (const name of given) {
    if (typeof name === 'string') {
      const prop = propNamed(site, name);
      if (prop === null) lacks = true;
      else if (!withs.includes(prop)) withs.push(prop);
    } else if (name !== null && typeof name === 'object') {
      for (const key in name) if (key !== 'not') throw new Error(`${site}: { ${key} } is none of what a list can be asked with: { not: name }`);
      for (const other of [name.not].flat()) {
        const prop = propNamed(site, other);
        if (prop !== null) nots.push(prop);
      }
    } else throw new Error(`${site}: a list is asked with names of properties, not ${JSON.stringify(name)}`);
  }
  return { withs, nots, lacks, scope: scopeOf(site) };
}

const meets = (its, row) => {
  for (let k = 0; k < its.withs.length; k += 1) if (memory.address(its.withs[k].id, row) === 0) return false;
  for (let k = 0; k < its.nots.length; k += 1) if (memory.address(its.nots[k].id, row) !== 0) return false;
  if (its.scope !== null) {
    let found = false;
    for (let k = 0; k < its.scope.length && !found; k += 1) found = memory.address(its.scope[k].id, row) !== 0;
    if (!found) return false;
  }
  return true;
};

class Turns {
  constructor(query, list, version) {
    this.query = query;
    this.list = list;
    this.version = version;
    this.at = 0;
    this.value = undefined;
    this.done = false;
  }

  next() {
    const { list, query } = this;
    while (this.at < list.length) {
      const thing = list[this.at];
      this.at += 1;
      if (this.version !== state.changes && (rowOf(thing) === 0 || !meets(query.its, rowOf(thing)))) continue;
      this.value = thing;
      return this;
    }
    this.value = undefined;
    this.done = true;
    return this;
  }

  return(value) {
    this.done = true;
    this.value = value;
    return this;
  }

  [Symbol.iterator]() {
    return this;
  }
}

class Listed {
  get length() {
    return this.list().length;
  }

  at(place) {
    return this.list().at(place);
  }

  every(judge) {
    return this.list().every(judge);
  }

  filter(judge) {
    return this.list().filter(judge);
  }

  find(judge) {
    return this.list().find(judge);
  }

  findIndex(judge) {
    return this.list().findIndex(judge);
  }

  forEach(visit) {
    this.list().slice().forEach((thing, at, all) => { if (rowOf(thing) !== 0) visit(thing, at, all); });
  }

  includes(thing) {
    return this.list().includes(thing);
  }

  indexOf(thing) {
    return this.list().indexOf(thing);
  }

  map(change) {
    return this.list().map(change);
  }

  reduce(...how) {
    return this.list().reduce(...how);
  }

  slice(...where) {
    return this.list().slice(...where);
  }

  some(judge) {
    return this.list().some(judge);
  }

  toJSON() {
    return this.list();
  }
}

class Query extends Listed {
  constructor(site, given) {
    super();
    this.site = site;
    this.names = given;
    this.its = null;
    this.held = NONE;
    this.version = -1;
    this.heard = -1;
  }

  get stamp() {
    this.its ??= condition(this.site, this.names);
    const { its } = this;
    if (its.scope !== null || its.withs.length === 0) return state.changes;
    let sum = 0;
    for (const prop of its.withs) sum += views.s[SIDE.VERSIONS + prop.id];
    for (const prop of its.nots) sum += views.s[SIDE.VERSIONS + prop.id];
    return sum;
  }

  list() {
    if (props.length === 0) return NONE;
    if (views.u.length === 0) memory.look();
    const { stamp } = this;
    this.heard = stamp;
    if (this.version === stamp) return this.held;
    this.version = stamp;
    const { its } = this;
    const found = [];
    this.held = found;
    if (its.lacks) return found;
    if (its.withs.length === 0) {
      for (let row = 1; row < state.high; row += 1) if (things[row] && meets(its, row)) found.push(things[row]);
      return found;
    }
    let least = its.withs[0];
    for (const prop of its.withs) if (prop.count < least.count) least = prop;
    const alone = its.withs.length === 1 && its.nots.length === 0 && its.scope === null;
    memory.eachRow(least, (row) => {
      if (alone || meets(its, row)) found.push(things[row]);
    });
    return found;
  }

  rows() {
    return this.list().map(rowOf);
  }

  [Symbol.iterator]() {
    const list = this.list();
    return new Turns(this, list, state.changes);
  }

  get news() {
    return this.heard !== this.stamp;
  }

  mark() {
    return this.stamp;
  }
}

export const isHaving = (value) => value instanceof Query;
const newQuery = (site, given) => new Query(site, given);

const namesIn = (given) => given.flatMap((name) => (typeof name === 'string' ? name : name?.not ?? []));
export const havingAt = (site, ...names) => {
  world.onAsked?.(null, namesIn(names));
  return askedOf(site, names, newQuery);
};

const NOTHING_CROSSED = ~(MASK.crossed | 1 << 29);

class Changes extends Listed {
  constructor(site, given, crossed) {
    super();
    const names = given.slice();
    this.grain = typeof names[0] === 'number' ? names.shift() : null;
    this.site = site;
    this.wants = [];
    const whole = [];
    for (const name of names) {
      if (typeof name !== 'string') {
        whole.push(name);
        continue;
      }
      let prop = byName.get(name) ?? null;
      let want = NOTHING_CROSSED;
      if (prop === null && name.includes('.')) {
        const cut = name.indexOf('.');
        prop = byName.get(name.slice(0, cut)) ?? null;
        if (prop !== null) want = this.maskOf(prop, name.slice(cut + 1));
      }
      prop ??= propNamed(site, name);
      if (prop === null) {
        whole.push(name);
        continue;
      }
      if (!whole.includes(prop.name)) whole.push(prop.name);
      if (crossed && prop.name === 'at') want = MASK.crossed;
      const had = this.wants.find((its) => its.prop === prop);
      if (had === undefined) this.wants.push({ prop, want });
      else had.want |= want;
    }
    this.its = condition(site, whole);
    this.queue = new Int32Array(64);
    this.head = 0;
    this.tail = 0;
    this.queued = new Uint8Array(1024);
    this.floors = new Map();
    this.first = true;
    this.readers = [];
    this.value = undefined;
    this.done = false;
    if (this.its.lacks) return;
    for (const { prop, want } of this.wants) this.listen(prop, want, false, false);
    if (this.grain === null) return;
    for (const { prop, want } of this.wants) this.listen(prop, want, true, false);
    if (this.wants.some(({ prop }) => prop.name === 'at')) {
      for (const name of ['at', 'rotation']) {
        const prop = byName.get(name);
        if (prop === undefined) continue;
        this.listen(prop, NOTHING_CROSSED, false, true);
        this.listen(prop, NOTHING_CROSSED, true, true);
      }
    }
  }

  maskOf(prop, field) {
    const entry = prop.entries.get(field);
    if (entry !== undefined) return (entry.leaves ?? [entry]).reduce((mask, leaf) => mask | leaf.bit, 1 << 31);
    const leaf = prop.leaves.find((its) => its.name === field || its.part === field);
    if (leaf !== undefined) return leaf.bit | 1 << 31;
    if (prop.leaf !== null && ['x', 'y', 'z', 'w', 'l', 'c', 'h', 'space', 'parent'].includes(field)) return NOTHING_CROSSED;
    throw new Error(`${this.site}: ${prop.name} has no field ${field}`);
  }

  listen(prop, want, laws, carries) {
    const reader = new memory.Reader(prop, laws);
    const visit = carries
      ? (row, mask) => { if (mask & want) this.carry(row, 0); }
      : (row, mask) => { if (mask & want) this.push(row, mask); };
    this.readers.push({ reader, visit });
  }

  carry(row, deep) {
    const on = memory.riding.of.get(row);
    if (on === undefined || deep > FARTHEST_RIDE) return;
    for (const rider of on) {
      this.push(rider, 0);
      this.carry(rider, deep + 1);
    }
  }

  push(row, mask) {
    if (this.grain > 0 && !(mask < 0 && !this.floors.has(row)) && !this.passes(row)) return;
    if (row >= this.queued.length) {
      const next = new Uint8Array(Math.max(row + 1, this.queued.length * 2));
      next.set(this.queued);
      this.queued = next;
    }
    if (this.queued[row] === 1) return;
    this.queued[row] = 1;
    if (this.tail === this.queue.length) {
      const next = new Int32Array(this.queue.length * 2);
      next.set(this.queue);
      this.queue = next;
    }
    this.queue[this.tail] = row;
    this.tail += 1;
  }

  passes(row) {
    foldedKey = 17;
    for (const { prop } of this.wants) {
      const at = memory.address(prop.id, row);
      if (at === 0) return false;
      for (const leaf of prop.leaves) {
        if (leaf.many !== 0) continue;
        const { f, i, u } = views;
        const from = at + leaf.offset;
        if (leaf.kind === 'position') {
          if (prop.name === 'at' && memory.worldPlace(row, SPOT)) for (let k = 0; k < 4; k += 1) fold(k === 0 ? SPOT[0] * this.grain : SPOT[k], this.grain);
          else for (let k = 0; k < 3; k += 1) fold(i[from + 2 + k] * CELL + f[from + 5 + k], this.grain);
        } else if (leaf.kind === 'time' || leaf.kind === 'since') fold(memory.timeOf(from), this.grain);
        else if (FOLDED_AS_FLOATS.has(leaf.kind)) for (let k = 0; k < (leaf.kind === 'rotation' ? 3 : leaf.size); k += 1) fold(f[from + k], this.grain);
        else foldedKey = Math.imul(foldedKey ^ u[from], 16777619);
      }
    }
    if (this.floors.get(row) === foldedKey) return false;
    this.floors.set(row, foldedKey);
    return true;
  }

  pull() {
    if (this.first) {
      this.first = false;
      for (const { reader } of this.readers) reader.skip();
      if (this.its.lacks) return;
      let least = this.its.withs[0];
      for (const prop of this.its.withs) if (prop.count < least.count) least = prop;
      memory.eachRow(least, (row) => {
        if (!meets(this.its, row)) return;
        if (this.grain > 0) this.passes(row);
        this.push(row, -1);
      });
      return;
    }
    for (const { reader, visit } of this.readers) if (reader.news) reader.read(visit);
  }

  next() {
    while (this.head < this.tail) {
      const row = this.queue[this.head];
      this.head += 1;
      this.queued[row] = 0;
      const thing = things[row];
      if (thing === 0 || !meets(this.its, row)) {
        this.floors.delete(row);
        continue;
      }
      this.value = thing;
      this.done = false;
      return this;
    }
    this.head = 0;
    this.tail = 0;
    this.value = undefined;
    this.done = true;
    return this;
  }

  return(value) {
    this.done = true;
    this.value = value;
    return this;
  }

  [Symbol.iterator]() {
    if (this.head > 0) {
      this.queue.copyWithin(0, this.head, this.tail);
      this.tail -= this.head;
      this.head = 0;
    }
    this.pull();
    return this;
  }

  list() {
    return [...this];
  }

  get news() {
    if (this.first || this.head < this.tail) return true;
    for (const { reader } of this.readers) if (reader.news) return true;
    return false;
  }

  mark() {
    let sum = this.first ? 0 : 1;
    for (const { reader } of this.readers) sum += reader.mark();
    return sum;
  }
}

const newChanges = (site, given) => new Changes(site, given, false);
const newCrossings = (site, given) => new Changes(site, given, true);
export const changedAt = (site, ...names) => askedOf(site, names, newChanges);
export const crossedAt = (site, ...names) => askedOf(site, names, newCrossings);

const endings = new Map();

class Gone extends Listed {
  constructor(site, given) {
    super();
    this.its = condition(site, given);
    this.at = 0;
    this.value = undefined;
    this.done = false;
    if (this.its.lacks) return;
    const key = this.its.withs.map((prop) => prop.id).sort((a, b) => a - b).join();
    this.ending = endings.get(key);
    if (this.ending === undefined) endings.set(key, this.ending = new memory.Ending(this.its.withs));
    this.at = this.ending.end;
    this.ending.readers.add(this);
  }

  next() {
    const { ending } = this;
    while (ending !== undefined && this.at < ending.end) {
      const entry = ending.log[this.at - ending.first];
      this.at += 1;
      const row = rowOf(entry.thing);
      if (row !== 0 && meets(this.its, row)) continue;
      if (this.its.scope !== null && !entry.near.some((prop) => this.its.scope.includes(prop))) continue;
      state.hand = entry;
      this.value = entry.thing;
      this.done = false;
      return this;
    }
    state.hand = null;
    this.value = undefined;
    this.done = true;
    return this;
  }

  return(value) {
    state.hand = null;
    this.done = true;
    this.value = value;
    return this;
  }

  [Symbol.iterator]() {
    if (this.ending !== undefined && this.at < this.ending.first) this.at = this.ending.first;
    return this;
  }

  list() {
    return [...this];
  }

  get news() {
    return this.ending !== undefined && this.at < this.ending.end;
  }

  mark() {
    return this.ending === undefined ? 0 : this.ending.end;
  }
}

const newGone = (site, given) => new Gone(site, given);
export const goneAt = (site, ...names) => askedOf(site, names, newGone);

const SPOT = new Float64Array(7);
const FOLDED_AS_FLOATS = new Set(['f32', 'vec2', 'vec3', 'vec4', 'quat', 'color', 'rotation']);
let foldedKey = 17;
const fold = (value, grain) => { foldedKey = Math.imul(foldedKey ^ Math.floor(value / grain), 16777619) ^ (foldedKey >>> 13); };
const ENDING = new Float64Array(4);
export const worldPosition = (thing, out) => {
  const row = rowOf(thing);
  if (row === 0) return false;
  return memory.worldPlace(row, out);
};

const newCondition = (site, given) => ({ its: condition(site, given), news: false, mark: () => 0 });

function boxAsked(shape) {
  const [space, x, y, z, a, b, c, reach] = views.n;
  if (shape === 0) return [space, x - a, y - a, z - a, x + a, y + a, z + a];
  if (shape === 2) return [space, x, y, z, x + a, y + a, z + a];
  return [space, Math.min(x, a) - reach, Math.min(y, b) - reach, Math.min(z, c) - reach, Math.max(x, a) + reach, Math.max(y, b) + reach, Math.max(z, c) + reach];
}

function find(site, shape, names) {
  world.onAsked?.(boxAsked(shape), namesIn(names));
  const { its } = askedOf(site, names, newCondition);
  if (its.lacks) return NONE;
  const { s } = views;
  let at = SIDE.NAMES;
  for (const prop of its.withs) s[at++] = prop.id;
  for (const prop of its.nots) s[at++] = prop.id;
  const count = engine.memory_find(shape, its.withs.length, its.nots.length);
  if (views.u.length === 0) memory.look();
  const found = [];
  const rows = views.s;
  for (let k = 0; k < count; k += 1) {
    const row = rows[SIDE.FOUND + k];
    if (its.scope === null || meets(its, row)) found.push(things[row]);
  }
  return found;
}

export function nearAt(site, about, reach, ...names) {
  if (views.u.length === 0) memory.look();
  const { n } = views;
  if (typeof about === 'number') {
    if (!worldPosition(about, SPOT)) return NONE;
    for (let k = 0; k < 4; k += 1) n[k] = SPOT[k];
  } else {
    if (about === null || typeof about !== 'object') throw new Error(`${site}: near() is asked about a thing or [space, x, y, z], not ${JSON.stringify(about)}`);
    const from = about[0];
    if (rowOf(from) !== 0) {
      if (!memory.placeFrom(about, SPOT)) return NONE;
      for (let k = 0; k < 4; k += 1) n[k] = SPOT[k];
    } else for (let k = 0; k < 4; k += 1) n[k] = about[k] ?? 0;
  }
  n[4] = reach;
  return find(site, 0, names);
}

export function intersectingAt(site, shape, ...names) {
  if (views.u.length === 0) memory.look();
  const { n } = views;
  if (rowOf(shape[0]) !== 0) {
    if (shape.length === 5) throw new Error(`${site}: intersecting() is asked about a cube in a space, not on a thing`);
    if (!memory.placeFrom([shape[0], shape[4], shape[5], shape[6]], ENDING) || !memory.placeFrom(shape, SPOT)) return NONE;
    shape = [SPOT[0], SPOT[1], SPOT[2], SPOT[3], ENDING[1], ENDING[2], ENDING[3], shape[7] ?? 0];
  }
  if (shape.length === 5) {
    for (let k = 0; k < 5; k += 1) n[k] = shape[k];
    return find(site, 2, names);
  }
  if (shape.length !== 7 && shape.length !== 8) throw new Error(`${site}: intersecting() is asked with [space, x, y, z, x2, y2, z2, reach] or [space, x, y, z, side], not ${shape.length} numbers`);
  for (let k = 0; k < 7; k += 1) n[k] = shape[k];
  n[7] = shape[7] ?? 0;
  return find(site, 1, names);
}

class Typed extends Listed {
  constructor(site, given) {
    super();
    [this.type] = given;
    if (!memory.isType(this.type) && isGame(site.path)) throw new Error(`${site}: no property has a field of the type "${this.type}"`);
    this.entries = memory.groupsOf(this.type);
    this.held = NONE;
    this.version = -1;
    this.heard = -1;
  }

  mark() {
    let sum = 0;
    for (const { prop } of this.entries) sum += views.s[SIDE.VERSIONS + prop.id];
    return sum;
  }

  get news() {
    return this.heard !== this.mark();
  }

  list() {
    if (views.u.length === 0) memory.look();
    const stamp = this.mark();
    this.heard = stamp;
    if (stamp === this.version) return this.held;
    this.version = stamp;
    const found = [];
    for (const { prop, name } of this.entries) {
      memory.eachRow(prop, (row) => {
        const root = memory.rootOf(prop, row);
        found.push(name === '' ? root : root[name]);
      });
    }
    this.held = found;
    return found;
  }

  [Symbol.iterator]() {
    return this.list()[Symbol.iterator]();
  }
}

const newTyped = (site, given) => new Typed(site, given);
export const typedAt = (site, type) => askedOf(site, [type], newTyped);

const bare = (path, name) => ({ path: 'lib/', line: 0, n: 0, asked: null, others: null, listed: true, toString: () => `${path} ${name}` });
const loose = (name, of) => {
  const sites = new Map();
  return (...given) => {
    const key = given.filter((item) => typeof item === 'string').join();
    let site = sites.get(key);
    if (site === undefined) sites.set(key, site = bare('core', name));
    return of(site, ...given);
  };
};
export const having = loose('having', havingAt);
export const near = loose('near', nearAt);
export const intersecting = loose('intersecting', intersectingAt);
export const typed = loose('typed', typedAt);
const sited = (name) => () => { throw new Error(`${name}() is asked by a line of a converted file: what is new is new for that line`); };
export const changed = sited('changed');
export const gone = sited('gone');
export const crossed = sited('crossed');

const hearers = new Map();
const homes = [];
const interned = new Map();
let groupsMade = 2;

export function group(...parts) {
  const key = parts.join('\n');
  let number = interned.get(key);
  if (number === undefined) interned.set(key, number = groupsMade++);
  return number;
}

export const groupOf = (thing) => memory.groupRow[rowOf(thing)];

export function regroup(thing, number) {
  const row = rowOf(thing);
  if (row !== 0) memory.groupRow[row] = number;
}

function homed(thing) {
  if (homes.length === 0 || memory.own[rowOf(thing)] === 1 || thing.at === undefined) return;
  for (const { fn } of homes) {
    const said = fn(thing.at, thing.size);
    if (typeof said === 'number') memory.groupRow[rowOf(thing)] = said;
  }
}

const { every: EVERY, laid: LAID } = MARK;
const tops = new Map();
const counts = new Map();
let laid = [];

function topThing(site, values, local) {
  const count = (counts.get(site.path) ?? 0) + 1;
  counts.set(site.path, count);
  const n = ((world.files.get(site.path) ?? 2047) << 20 | count) >>> 0;
  const its = { thing: null, values, n, key: `${site.path}#${count}`, local, block: null };
  its.thing = memory.make(local, { file: n - 1 }, true);
  memory.setKey(rowOf(its.thing), its.key);
  if (!local) {
    memory.keepRow(its.thing);
    laid.push(its);
    tops.set(n, its);
  }
  memory.fillThing(its.thing, values, local ? EVERY : LAID);
  homed(its.thing);
  return its.thing;
}

export function spawnAt(site, values = {}) {
  run.add = 0;
  if (values === null || typeof values !== 'object') throw new Error(`${site}: spawn() takes { property: value }, not ${JSON.stringify(values)}`);
  if (engine === null) return { ...values };
  const local = memory.isLocal(values);
  if (run.rule === 0 && !local) return memory.throwaway(values);
  if (run.rule === 3) return topThing(site, values, local);
  const thing = memory.make(local, undefined, true);
  try {
    memory.fillThing(thing, values, EVERY);
  } catch (error) {
    memory.finish(thing, true);
    throw new Error(`${site}: ${error.message}`, { cause: error });
  }
  homed(thing);
  return thing;
}

export const spawn = (values) => spawnAt(bare('core', 'spawn'), values);

export function destroy(what) {
  if (what === null || what === undefined) return;
  if (what instanceof Hearer) {
    what.end();
    return;
  }
  if (typeof what !== 'number') throw new TypeError(`destroy() takes a thing or what on() answered, not ${typeof what}`);
  if (rowOf(what) === 0 || !memory.mayEnd(what)) return;
  memory.finish(what, true);
}

export function drop(owner, key) {
  if (typeof owner === 'number') {
    const prop = byName.get(key);
    if (prop !== undefined) {
      memory.remove(owner, prop);
      memory.unhold(owner, key);
      return true;
    }
    const inner = memory.folders.get(key);
    if (inner !== undefined) {
      for (const name of inner.values()) drop(owner, name);
    }
    memory.dropExtra(owner, key);
    return true;
  }
  const folder = memory.folderOf(owner, key);
  if (folder !== null) return drop(folder.thing, `${folder.path}/${String(key)}`);
  return delete owner[key];
}

export function within(key, owner) {
  if (typeof owner === 'number') {
    const prop = byName.get(key);
    const row = rowOf(owner);
    if (prop !== undefined && (row === 0 ? memory.holds(owner, key) : memory.has(prop.id, row))) return true;
    const inner = memory.folders.get(key);
    return memory.hasExtra(owner, key) || (inner !== undefined && [...inner.values()].some((name) => within(name, owner)));
  }
  const folder = memory.folderOf(owner, key);
  if (folder !== null) return within(`${folder.path}/${String(key)}`, folder.thing);
  return key in owner;
}

export const perPlayer = (thing) => memory.perPlayerRow[rowOf(thing)] === 1;

const orders = [];
export function madeBefore(a, b) {
  if (typeof a === 'function') {
    orders.push(a);
    return undefined;
  }
  return rowOf(a) !== 0 && rowOf(b) !== 0 && memory.isBefore(rowOf(a), rowOf(b));
}

export const stood = new Map();

export function standin(thing, how) {
  const row = rowOf(thing);
  if (row === 0) return null;
  const copy = memory.make(true, null, false);
  if (how !== 'none') {
    for (const prop of props) {
      if (memory.has(prop.id, row)) memory.copyTo(prop, row, rowOf(copy));
    }
    memory.copyExtras(thing, copy);
  }
  if (how !== false) {
    stood.set(rowOf(copy), thing);
    memory.hide(row, 1);
  }
  return copy;
}

const watched = new Map();

export function watch(thing, fn) {
  if (rowOf(thing) === 0) return;
  const had = watched.get(thing);
  if (had !== undefined) {
    if (!had.includes(fn)) had.push(fn);
    return;
  }
  watched.set(thing, [fn]);
  memory.takeMark(rowOf(thing), MARK.watch);
}

export function tellWatchers() {
  let left = watched.size;
  for (const thing of watched.keys()) {
    if (left-- === 0) break;
    const ended = rowOf(thing) === 0;
    if (!ended && !memory.takeMark(rowOf(thing), MARK.watch)) continue;
    const fns = watched.get(thing);
    watched.delete(thing);
    for (const fn of fns) guarded(() => fn(thing, ended), 'watch()');
  }
}

function guarded(work, where) {
  try {
    return work();
  } catch (error) {
    run.rule = 2;
    run.add = 0;
    run.thing = null;
    state.hand = null;
    world.fault(error, where);
    return undefined;
  }
}

class Hearer {
  constructor(name, fn, path) {
    this.name = name;
    this.fn = fn;
    this.path = path;
    this.sites = new Set();
    this.rest = null;
    this.tick = 0;
    this.ran = false;
    this.began = 0;
    this.ended = false;
  }

  wake() {
    this.rest = null;
  }

  due(anew) {
    const now = performance.now();
    if (anew) this.began = now;
    return now - this.began > BUDGET_MS;
  }

  news(path) {
    let sum = 0;
    for (const site of sitesOf.get(path) ?? NONE) for (const asked of site.others.values()) sum += asked.mark();
    return sum;
  }

  end() {
    this.ended = true;
    const list = hearers.get(this.name);
    const at = list === undefined ? -1 : list.indexOf(this);
    if (at >= 0) hearers.set(this.name, list.filter((other) => other !== this));
    const home = homes.indexOf(this);
    if (home >= 0) homes.splice(home, 1);
  }

  get rests() {
    if (this.rest === null) return false;
    if (this.rest !== 'loop') return this.tick === state.tick;
    for (const site of this.sites) for (const asked of site.others.values()) if (asked.news) return false;
    return true;
  }

  hear(given) {
    if (this.ended || this.rests) return undefined;
    const outer = hearing;
    hearing = this;
    run.rule = 2;
    run.add = 0;
    run.thing = null;
    this.rest = null;
    this.began = performance.now();
    this.tick = state.tick;
    try {
      const said = this.fn(...given);
      this.ran = true;
      if (typeof said === 'string') this.rest = said;
      return said;
    } catch (error) {
      state.hand = null;
      world.fault(error, this.path ?? `on("${this.name}")`);
      return undefined;
    } finally {
      hearing = outer;
      run.rule = 2;
      run.add = 0;
      run.thing = null;
    }
  }
}

export function on(name, fn, path = null) {
  if (name === 'made' && typeof fn !== 'function') return run.rule !== 3;
  if (typeof fn !== 'function') throw new TypeError(`on("${name}") takes a function`);
  const hearer = new Hearer(name, fn, typeof path === 'string' ? path : null);
  if (name === 'home') {
    homes.push(hearer);
    for (let row = 1; row < state.high; row += 1) if (things[row]) homed(things[row]);
    return hearer;
  }
  if (name === 'end') return undefined;
  if (name === 'made' || name === 'asks') return hearer;
  hearers.set(name, [...(hearers.get(name) ?? []), hearer]);
  world.onHeard?.(name, hearer);
  return hearer;
}

export function emit(name, ...given) {
  const list = hearers.get(name);
  if (list === undefined) return undefined;
  let said;
  for (const hearer of list) {
    const answer = hearer.hear(given);
    if (answer !== undefined) said = answer;
  }
  return said;
}

export const isHeard = (name) => (hearers.get(name)?.length ?? 0) !== 0;

export const time = {
  get now() { return state.now; },
  set now(_) { throw new Error('time.now is the world clock: room.reset() begins it anew'); },
  get scale() { return state.scale; },
  set scale(value) {
    if (run.rule === 0) return;
    const next = Math.min(1, Math.max(0, +value || 0));
    if (next === state.scale) return;
    state.scale = next;
    state.net?.share('time.scale', next);
  },
};

const mix = (a, b, c) => {
  let h = Math.imul(a ^ 0x9e3779b9, 0x85ebca6b);
  h = Math.imul(h ^ (h >>> 13) ^ b, 0xc2b2ae35);
  h = Math.imul(h ^ (h >>> 16) ^ c, 0x27d4eb2f);
  h = Math.imul(h ^ (h >>> 15), 0x85ebca6b);
  h ^= h >>> 13;
  h = Math.imul(h, 0xc2b2ae35);
  return (h ^ (h >>> 16)) >>> 0;
};
const hashText = (text) => {
  let hash = 2166136261;
  for (let k = 0; k < text.length; k += 1) hash = Math.imul(hash ^ text.charCodeAt(k), 16777619);
  return hash;
};
const turnOf = new Uint32Array(memory.own.length);
const tickOf = new Float64Array(memory.own.length).fill(-1);
let loosely = (globalThis.crypto?.getRandomValues(new Uint32Array(1))[0] ?? 1) | 1;

export function random() {
  if (run.rule === 3) return mix(hashText(top.path), top.turn++, 7) / 4294967296;
  if (!world.ticking) {
    loosely = (loosely + 0x6d2b79f5) | 0;
    return mix(loosely, 1, 2) / 4294967296;
  }
  const tick = Math.round(state.now * 60);
  const row = rowOf(run.thing);
  if (tickOf[row] !== state.tick) {
    tickOf[row] = state.tick;
    turnOf[row] = 0;
  }
  const turn = turnOf[row]++;
  const [a, b] = row === 0 ? [0, 0] : memory.identityOf(row);
  return mix(tick, mix(a, b, 3), turn) / 4294967296;
}

export function module(path, exports, facts = {}) {
  world.modules.set(path, { path, exports, facts });
  if (facts.scope) world.scopes.set(path, facts.scope);
  world.news += 1;
  world.onModule?.(path, exports, facts);
}

export function later(path, load) {
  const was = run.rule;
  world.coming += 1;
  return again(load, path).then((exports) => {
    run.rule = was === 3 ? 2 : run.rule;
    world.news += 1;
    return exports;
  }).finally(() => {
    world.coming -= 1;
    world.cameAt = performance.now();
  });
}

function readyValues(values, named) {
  const link = (prop, value) => {
    const one = (leaf, item) => {
      if (leaf.kind === 'thing' && typeof item === 'string') return named(item);
      if (leaf.kind === 'position' && Array.isArray(item) && typeof item[0] === 'string') return [named(item[0]), ...item.slice(1)];
      return item;
    };
    const leafed = (leaf, item) => (leaf.many !== 0 && Array.isArray(item) ? item.map((each) => one(leaf, each)) : one(leaf, item));
    if (prop.leaf !== null) return leafed(prop.leaf, value);
    if (value === null || typeof value !== 'object' || Array.isArray(value)) return value;
    return Object.fromEntries(Object.entries(value).map(([name, item]) => {
      const entry = prop.entries.get(name);
      return [name, entry !== undefined && !entry.leaves ? leafed(entry, item) : item];
    }));
  };
  const out = {};
  for (const [name, value] of Object.entries(values)) {
    const prop = byName.get(name);
    out[name] = prop === undefined ? value : link(prop, value);
  }
  return out;
}

const KEEPS = new Map([['player', 'player'], ['player,room', 'room'], ['player,slot', 'slot']]);
const filled = new Map();

function perFacts(block) {
  const where = `${block.file}:${block.line}: ${block.name}`;
  const isPrivate = block.private === true;
  if (block.per === undefined || block.per === null) {
    if (isPrivate) throw new Error(`${where}: private: true goes with per: [player, room] or per: [player, slot]`);
    return null;
  }
  const keep = KEEPS.get(String(block.per));
  if (keep === undefined) throw new Error(`${where}: per: ${JSON.stringify(block.per)}: it is player, [player, room] or [player, slot]`);
  if (isPrivate && keep === 'player') throw new Error(`${where}: private: true goes with per: [player, room] or per: [player, slot]`);
  return { key: `${block.file}/${block.name}`, keep, private: isPrivate };
}

export function layBlocks(blocks) {
  blocks.forEach((block, at) => {
    const facts = perFacts(block);
    if (facts !== null) memory.perBlocks.set(at, facts);
  });
  const shared = blocks.map((block, n) => ({ ...block, n: n + 1 })).filter((block) => block.per === undefined || block.per === null);
  const names = new Map();
  const its = shared.map((block) => {
    const thing = memory.make(false, { file: block.n - 1 }, true);
    const key = `${block.file}/${block.name}`;
    memory.keepRow(thing);
    memory.setKey(rowOf(thing), key);
    if (!names.has(block.name)) names.set(block.name, thing);
    names.set(key, thing);
    return { thing, values: null, n: block.n, key, local: false, block };
  });
  for (const one of its) {
    const { block } = one;
    const named = (name) => {
      const thing = names.get(`${block.file}/${name}`) ?? names.get(name);
      if (thing === undefined) throw new Error(`${block.file}:${block.line}: ${block.name} names the thing ${name}, and no block is named so`);
      return thing;
    };
    try {
      one.values = readyValues(block.props, named);
      memory.fillThing(one.thing, one.values, LAID);
    } catch (error) {
      throw new Error(`${block.file}:${block.line}: ${block.name}: ${error.message}`, { cause: error });
    }
    laid.push(one);
    tops.set(one.n, one);
    homed(one.thing);
  }
  return names;
}

export function layMine(blocks, names, player) {
  const mine = [];
  const own = blocks.map((block, at) => ({ block, at })).filter(({ at }) => memory.perOf(at) !== null);
  const isBody = ({ block }) => block.props.at !== undefined;
  for (const { block, at } of [...own.filter(isBody), ...own.filter((one) => !isBody(one))]) {
    const thing = memory.make(false, { per: at, player: state.net?.me ?? 1 }, true);
    memory.asPer(rowOf(thing), at);
    const named = (name) => names.get(`${block.file}/${name}`) ?? names.get(name) ?? null;
    try {
      const values = readyValues(block.props, named);
      memory.fillThing(thing, { ...(byName.has('player') ? { player } : {}), ...values }, EVERY);
      filled.set(rowOf(thing), values);
    } catch (error) {
      throw new Error(`${block.file}:${block.line}: ${block.name}: ${error.message}`, { cause: error });
    }
    homed(thing);
    mine.push(thing);
  }
  return mine;
}

state.onRefill = (row) => {
  const values = filled.get(row);
  if (values === undefined) throw new Error('only what a block lays for this player is laid anew');
  const thing = things[row];
  memory.emptyThing(thing);
  memory.fillThing(thing, values, EVERY);
  homed(thing);
};

state.onRestart = (keeps) => {
  for (let row = 1; row < state.high; row += 1) if (things[row] && memory.own[row] === 0 && !keeps(row)) memory.finish(things[row], false);
  for (const one of laid) {
    if (rowOf(one.thing) !== 0) continue;
    memory.make(false, { file: one.n - 1 }, true, one.thing);
    memory.setKey(rowOf(one.thing), one.key);
  }
  for (const one of laid) {
    if (memory.isFilled(rowOf(one.thing))) continue;
    memory.fillThing(one.thing, one.values, LAID);
    homed(one.thing);
  }
};

state.onEnd = (thing, row) => {
  const hidden = stood.get(row);
  if (hidden === undefined) return;
  stood.delete(row);
  if (rowOf(hidden) !== 0) memory.hide(rowOf(hidden), -1);
};

export function forget() {
  hearers.clear();
  homes.length = 0;
  interned.clear();
  endings.clear();
  sitesOf.clear();
  watched.clear();
  stood.clear();
  tops.clear();
  filled.clear();
  counts.clear();
  laid = [];
  orders.length = 0;
  groupsMade = 2;
  world.modules.clear();
  world.scopes.clear();
  world.files.clear();
  tickOf.fill(-1);
}
