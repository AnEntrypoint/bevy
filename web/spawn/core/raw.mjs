import { CELL } from './layout.mjs';
import * as memory from './memory.mjs';

const { address, views } = memory;
const FLOATS = new Set(['f32', 'vec2', 'vec3', 'vec4', 'quat', 'color', 'rotation']);
const SIGNED = new Set(['i8', 'i16', 'i32']);
const TOLD = { flag: 'u8', enum: 'u8', key: 'u32', since: 'time' };
const PLACE = [{ name: 'space', kind: 'i32', n: 1 }, { name: 'in', kind: 'thing', n: 1 }, { name: 'xyz', kind: 'f64', n: 3 }];
const [FLOAT, WORD, INT, FAR, TIME, TEXT, LIST] = [0, 1, 2, 3, 4, 5, 6];

let ready = null;
let from = null;

function fieldOf(leaf, spots, lists) {
  const count = leaf.many || 1;
  const wide = FLOATS.has(leaf.kind) ? leaf.scalars / (leaf.many > 0 ? count : 1) : 1;
  if (leaf.many < 0) {
    if (leaf.kind === 'position') {
      const at = spots.length;
      PLACE.forEach((_, part) => {
        lists.set(at + part, { leaf, wide: 1, part });
        spots.push([LIST, leaf.offset]);
      });
      return { name: leaf.name, list: true, cols: PLACE.map((col) => ({ ...col, n: 1 })) };
    }
    const size = leaf.kind === 'rotation' ? 3 : leaf.size;
    const its = FLOATS.has(leaf.kind) ? size : 1;
    lists.set(spots.length, { leaf, wide: its });
    spots.push([LIST, leaf.offset]);
    return { name: leaf.name, list: true, cols: [{ kind: FLOATS.has(leaf.kind) ? 'f32' : TOLD[leaf.kind] ?? leaf.kind, n: 1 }] };
  }
  const cols = [];
  if (leaf.kind === 'position') {
    for (let k = 0; k < count; k += 1) {
      const at = leaf.offset + k * leaf.size;
      spots.push([INT, at], [WORD, at + 1], [FAR, at + 2], [FAR, at + 3], [FAR, at + 4]);
      for (const col of PLACE) cols.push({ ...col, name: count > 1 ? `${k}.${col.name}` : col.name });
    }
    return { name: leaf.name, list: false, cols };
  }
  const read = FLOATS.has(leaf.kind) ? FLOAT : SIGNED.has(leaf.kind) ? INT : leaf.kind === 'time' || leaf.kind === 'since' ? TIME : leaf.kind === 'text' ? TEXT : WORD;
  for (let k = 0; k < count; k += 1) for (let part = 0; part < wide; part += 1) spots.push([read, leaf.offset + k * leaf.size + part]);
  cols.push({ kind: FLOATS.has(leaf.kind) ? 'f32' : TOLD[leaf.kind] ?? leaf.kind, n: count * wide });
  return { name: leaf.name, list: false, cols };
}

function propsOf() {
  if (from === memory.planned()) return ready;
  from = memory.planned();
  ready = memory.props.filter((prop) => !prop.local && prop.leaves.some((leaf) => leaf.shared)).map((prop) => {
    const spots = [];
    const lists = new Map();
    const fields = prop.leaves.filter((leaf) => leaf.shared).map((leaf) => fieldOf(leaf, spots, lists));
    return { id: prop.id, name: prop.name, secret: prop.secret, server: prop.server, fields, lists, reads: Uint8Array.from(spots, ([read]) => read), offsets: Uint32Array.from(spots, ([, at]) => at) };
  });
  const named = new Set(ready.map((prop) => prop.name));
  for (const prop of memory.props) if (!prop.local && !named.has(prop.name)) ready.push({ id: prop.id, name: prop.name, secret: prop.secret, server: prop.server, fields: [], lists: new Map(), reads: new Uint8Array(0), offsets: new Uint32Array(0) });
  return ready;
}

const spaceOf = ([from]) => (memory.rowOf(from) === 0 ? from || 0 : 0);
const carrierOf = ([from]) => (memory.rowOf(from) === 0 ? 0 : from);
const PLACES = [
  { give: (items) => items.map(spaceOf), count: (items) => items.length, take: (old, items, k) => [items[k] !== 0 || carrierOf(old) === 0 ? items[k] : old[0], old[1], old[2], old[3]] },
  { give: (items) => items.map(carrierOf), count: (items) => items.length, take: (old, items, k) => [items[k] !== 0 ? items[k] : spaceOf(old), old[1], old[2], old[3]] },
  { give: (items) => items.flatMap(([, x = 0, y = 0, z = 0]) => [x, y, z]), count: (items) => items.length / 3, take: (old, items, k) => [old[0], items[k * 3], items[k * 3 + 1], items[k * 3 + 2]] },
];
const NOWHERE = [0, 0, 0, 0];

const take = (at, read) => {
  switch (read) {
    case FLOAT: return views.f[at];
    case WORD: return views.u[at];
    case INT: return views.i[at];
    case FAR: return views.i[at] * CELL + views.f[at + 3];
    case TIME: return memory.timeOf(at);
    default: return 0;
  }
};

const give = (at, read, value) => {
  switch (read) {
    case FLOAT: views.f[at] = value; break;
    case WORD: views.u[at] = value; break;
    case INT: views.i[at] = value; break;
    case FAR: {
      const cell = Math.floor(value / CELL);
      views.i[at] = cell;
      views.f[at + 3] = value - cell * CELL;
      break;
    }
    case TIME: memory.setTime(at, value); break;
    case TEXT: memory.setText(at, value); break;
    default: throw new Error('a list is stored by storeList');
  }
};

export const raw = {
  props: propsOf,
  rows: memory.rows,
  drain: memory.drain,
  makeThing: memory.makeThing,
  perOf: memory.perOf,
  refill: (row) => memory.state.onRefill(row),
  attach: memory.attach,
  detach: memory.detach,
  wrote: memory.wrote,
  end: memory.end,
  restart: memory.restart,
  now: memory.now,
  scale: memory.scale,
  setScale: memory.setScale,
  shiftClock: memory.shiftClock,
  refOf: memory.handleOf,
  rowOfRef: memory.rowOfHandle,
  rowOfThing: memory.rowOfThing,
  keyOf: memory.keyOf,
  count: memory.count,
  load(prop, row, out) {
    const at = address(prop.id, row);
    const { reads, offsets } = prop;
    for (let k = 0; k < reads.length; k += 1) out[k] = take(at + offsets[k], reads[k]);
  },
  scalar: (prop, row, k) => take(address(prop.id, row) + prop.offsets[k], prop.reads[k]),
  text: (prop, row, k) => memory.textOf(address(prop.id, row) + prop.offsets[k]),
  store(prop, row, first, count, values) {
    const at = address(prop.id, row);
    if (at === 0) return;
    for (let k = 0; k < count; k += 1) give(at + prop.offsets[first + k], prop.reads[first + k], values[k]);
  },
  list(prop, row, first) {
    const { wide, part } = prop.lists.get(first);
    const items = memory.listOf(address(prop.id, row) + prop.offsets[first]);
    if (part !== undefined) return PLACES[part].give(items);
    return wide === 1 ? items : items.flat();
  },
  storeList(prop, row, first, items) {
    const { leaf, wide, part } = prop.lists.get(first);
    if (part !== undefined) {
      const at = address(prop.id, row) + prop.offsets[first];
      const old = memory.listOf(at).slice();
      const its = PLACES[part];
      memory.setList(at, leaf, Array.from({ length: its.count(items) }, (_, k) => its.take(old[k] ?? NOWHERE, items, k)));
      return;
    }
    memory.setList(address(prop.id, row) + prop.offsets[first], leaf, wide === 1 ? items : Array.from({ length: items.length / wide }, (_, k) => items.slice(k * wide, (k + 1) * wide)));
  },
};
