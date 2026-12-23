import { BOOL, F32, F64, I16, I32, I8, PLAYER, TEXT, THING, isFloat } from './schema.mjs';

const PLACE_GRAIN = 512;
const TURN_GRAIN = 8192;
const SPEED_GRAIN = 256;
const GRAINS = { at: PLACE_GRAIN, rotation: TURN_GRAIN, velocity: SPEED_GRAIN };

export const quantised = (cell) => GRAINS[cell.glide] !== undefined;

const putOne = (w, kind, value, names) => {
  if (kind === F32) w.f32(value);
  else if (kind === F64) w.f64(value);
  else if (kind === I8 || kind === I16 || kind === I32) w.int(value);
  else if (kind === BOOL) w.u8(value ? 1 : 0);
  else if (kind === TEXT) w.text(value);
  else if (kind === THING) names.putThing(w, value);
  else if (kind === PLAYER) w.uint(names.author(value));
  else w.uint(value);
};

const takeOne = (r, kind, names) => {
  if (kind === F32) return r.f32();
  if (kind === F64) return r.f64();
  if (kind === I8 || kind === I16 || kind === I32) return r.int();
  if (kind === BOOL) return r.u8();
  if (kind === TEXT) return r.text();
  if (kind === THING) return names.takeThing(r);
  if (kind === PLAYER) return names.authorAt(r.uint());
  return r.uint();
};

const awaited = (prop, spot, i) => {
  const wait = prop.waits.get(spot);
  return wait === undefined ? null : wait.ids ? wait.ids[i] ?? null : wait.of;
};

export function putCell(w, prop, cell, row, rough, names) {
  if (cell.list) {
    const items = prop.lists.get(row * prop.scalars + cell.first) ?? [];
    w.uint(items.length);
    for (let i = 0; i < items.length; i += 1) {
      const id = cell.list.kind === THING && items[i] === 0 && prop.waits.size > 0 ? awaited(prop, row * prop.scalars + cell.first, i) : null;
      if (id) names.putId(w, id.a, id.n);
      else putOne(w, cell.list.kind, items[i], names);
    }
    return;
  }
  const base = row * prop.scalars + cell.first;
  const grain = rough ? GRAINS[cell.glide] : 0;
  for (let i = 0; i < cell.n; i += 1) {
    const kind = prop.kinds[cell.first + i];
    const value = kind === TEXT ? prop.texts.get(base + i) ?? '' : prop.shadow[base + i];
    const id = kind === THING && value === 0 && prop.waits.size > 0 ? awaited(prop, base + i, 0) : null;
    if (id) names.putId(w, id.a, id.n);
    else if (grain && isFloat(kind)) w.int(Math.round(value * grain));
    else putOne(w, kind, value, names);
  }
}

export function takeCell(r, prop, cell, rough, names) {
  if (cell.list) {
    const count = r.uint();
    if (count > r.left) throw new RangeError('a list in a packet ends early');
    return [Array.from({ length: count }, () => takeOne(r, cell.list.kind, names))];
  }
  const grain = rough ? GRAINS[cell.glide] : 0;
  const out = new Array(cell.n);
  for (let i = 0; i < cell.n; i += 1) {
    const kind = prop.kinds[cell.first + i];
    out[i] = grain && isFloat(kind) ? r.int() / grain : takeOne(r, kind, names);
  }
  return out;
}

export function putSums(w, prop, cell, sums) {
  let some = 0;
  for (let i = 0; i < cell.n; i += 1) if (sums[i] !== 0) some += 2 ** i;
  w.uint(some);
  for (let i = 0; i < cell.n; i += 1) {
    if (sums[i] === 0) continue;
    if (isFloat(prop.kinds[cell.first + i])) w.f64(sums[i]);
    else w.int(sums[i]);
  }
}

export function takeSums(r, prop, cell) {
  let some = r.uint();
  const sums = new Float64Array(cell.n);
  for (let i = 0; i < cell.n; i += 1) {
    if (some % 2 === 1) sums[i] = isFloat(prop.kinds[cell.first + i]) ? r.f64() : r.int();
    some = Math.floor(some / 2);
  }
  return sums;
}
