import { hashText } from './bytes.mjs';

export const F32 = 0;
export const F64 = 1;
export const U8 = 2;
export const U16 = 3;
export const U32 = 4;
export const I8 = 5;
export const I16 = 6;
export const I32 = 7;
export const BOOL = 8;
export const TEXT = 9;
export const THING = 10;
export const PLAYER = 11;

const KINDS = { f32: F32, f64: F64, time: F64, u8: U8, enum: U8, u16: U16, u32: U32, i8: I8, i16: I16, i32: I32, bool: BOOL, text: TEXT, thing: THING, player: PLAYER };
const LIMITS = { [U8]: [0, 255], [U16]: [0, 65535], [U32]: [0, 4294967295], [I8]: [-128, 127], [I16]: [-32768, 32767], [I32]: [-2147483648, 2147483647] };
const WHOLE = new Set(['at', 'rotation', 'velocity', 'size']);
const PAGE = 16;

export const isFloat = (kind) => kind === F32 || kind === F64;
export const countsOn = (kind) => kind <= I32;

export const settle = (kind, value) => {
  if (kind === F32) return Math.fround(value);
  if (kind === F64) return value;
  const [low, high] = LIMITS[kind];
  return Math.min(high, Math.max(low, Math.trunc(value)));
};

const kindOf = (name, prop, field) => {
  const kind = KINDS[name];
  if (kind === undefined) throw new Error(`${prop}.${field}: the network knows no column of type "${name}"`);
  return kind;
};

export function compile(source, index) {
  const cols = [];
  let scalars = 0;
  for (const field of source.fields) {
    if (field.local) continue;
    for (const col of field.cols) {
      const kind = kindOf(col.kind, source.name, field.name);
      cols.push({ field: field.name, part: col.name ?? '', kind, n: col.n, list: field.list === true, first: scalars });
      scalars += field.list ? 1 : col.n;
    }
  }
  const cells = [];
  const kinds = new Uint8Array(scalars);
  const add = (from, count, kind, list) => cells.push({ bit: cells.length + 1, first: from, n: count, list, glide: kind, adds: !list && kind === '' });
  if (WHOLE.has(source.name) && cols.every((col) => !col.list)) {
    if (scalars > 0) add(0, scalars, source.name, null);
  } else {
    const byField = new Map();
    for (const col of cols) byField.set(col.field, [...(byField.get(col.field) ?? []), col]);
    for (const group of byField.values()) {
      const total = group.reduce((sum, col) => sum + (col.list ? 1 : col.n), 0);
      if (group[0].list) for (const col of group) add(col.first, 1, '', col);
      else if (total <= PAGE) add(group[0].first, total, '', null);
      else for (let from = 0; from < total; from += PAGE) add(group[0].first + from, Math.min(PAGE, total - from), '', null);
    }
  }
  for (const col of cols) for (let i = 0; i < (col.list ? 1 : col.n); i += 1) kinds[col.first + i] = col.kind;
  for (const cell of cells) for (let i = 0; i < cell.n; i += 1) if (!countsOn(kinds[cell.first + i])) cell.adds = false;
  const words = Math.ceil((cells.length + 1) / 32);
  const every = new Uint32Array(words);
  for (let bit = 0; bit <= cells.length; bit += 1) every[bit >>> 5] |= 1 << (bit & 31);
  const fieldFirst = new Map();
  for (const col of cols) if (!fieldFirst.has(col.field)) fieldFirst.set(col.field, col.first);
  const cellOf = new Uint16Array(scalars);
  cells.forEach((cell, at) => { for (let i = 0; i < cell.n; i += 1) cellOf[cell.first + i] = at; });
  const shape = `${source.name}(${cols.map((col) => `${col.field}.${col.part}:${col.kind}x${col.n}${col.list ? '[]' : ''}`).join(',')})`;
  return { index, id: source.id, name: source.name, cols, cells, kinds, scalars, words, every, fieldFirst, cellOf, shape, source };
}

export function describe(props) {
  return props.map((prop) => ({ name: prop.name, fields: prop.cols.map((col) => ({ name: col.field, list: col.list, cols: [{ name: col.part, kind: Object.keys(KINDS).find((key) => KINDS[key] === col.kind), n: col.n }] })) }));
}

export const fingerprint = (props) => hashText(props.map((prop) => prop.shape).join(';'));
