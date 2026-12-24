export const ROW_BITS = 17;
export const ROWS = 1 << ROW_BITS;
export const ROW_MASK = ROWS - 1;
export const CELL = 8;
export const PROPS = 1024;
const PAGE_WORDS = 1 << 14;
const PAGE_SHIFT = 8;
const LEAST_SHIFT = 2;

export const KIND = Object.freeze({
  f32: 0, u32: 1, i32: 2, u8: 3, u16: 4, i8: 5, i16: 6, bool: 7, flag: 8, enum: 9, text: 10, time: 11, since: 12, key: 13,
  player: 14, thing: 15, vec2: 16, vec3: 17, vec4: 18, quat: 19, position: 20, rotation: 21, color: 22,
});

const TYPES = {
  f32: 'f32', u32: 'u32', i32: 'i32', u8: 'u8', u16: 'u16', i8: 'i8', i16: 'i16', bool: 'bool', u1: 'flag', text: 'text', time: 'time', since29: 'since', key: 'key',
  player: 'player', thing: 'thing', vec2f: 'vec2', vec3f: 'vec3', vec4f: 'vec4', quat: 'quat', position: 'position', rotation: 'rotation', color: 'color',
};
const TOLD = { flag: 'u8', enum: 'u8', since: 'time', key: 'u32', rotation: 'vec3f', color: 'vec3f', vec2: 'vec2f', vec3: 'vec3f', vec4: 'vec4f' };
const WORDS = { vec2: 2, vec3: 3, color: 3, time: 3, since: 3, vec4: 4, quat: 4, position: 8, rotation: 7 };
const SCALARS = { vec2: 2, vec3: 3, color: 3, rotation: 3, vec4: 4, quat: 4, position: 5 };
const RANGES = { u8: [0, 255], u16: [0, 65535], u32: [0, 4294967295], i8: [-128, 127], i16: [-32768, 32767], i32: [-2147483648, 2147483647], flag: [0, 1] };
const EMPTY = {
  bool: false, text: '', player: null, thing: null, vec2: [0, 0], vec3: [0, 0, 0], vec4: [0, 0, 0, 0], quat: [0, 0, 0, 1], position: [0, 0, 0, 0], rotation: [0, 0, 0], color: [1, 0, 0],
};
const MANY = /^([a-z]+\d*f?)\[(\d*)\]$/;

export const wordsOf = (kind) => WORDS[kind] ?? 1;

const fault = (prop, field, said) => new Error(`${prop.path ?? prop.name}: ${field ? `the field ${field}` : 'its schema'} ${said}`);

function leafOf(prop, name, given, local) {
  let type = given;
  let extra = {};
  if (given !== null && typeof given === 'object' && !Array.isArray(given)) {
    if (given.is === undefined) throw fault(prop, name, `is ${JSON.stringify(given)}, which names no type`);
    extra = given;
    type = given.is;
  }
  let many = 0;
  let kind = null;
  let values = null;
  if (Array.isArray(type)) {
    kind = 'enum';
    values = type.map(String);
  } else {
    const list = MANY.exec(type);
    if (list) {
      type = list[1];
      many = list[2] === '' ? -1 : Number(list[2]);
    }
    kind = TYPES[type];
    if (kind === undefined) return null;
  }
  const words = wordsOf(kind);
  const starts = extra.starts ?? (many !== 0 ? [] : kind in EMPTY ? EMPTY[kind] : kind === 'enum' ? values[0] : 0);
  const [low, high] = RANGES[kind] ?? [-Infinity, Infinity];
  return {
    name, prop, kind, many, values, local, starts,
    places: values && new Map(values.map((value, i) => [value, i])),
    size: words,
    words: many > 0 ? words * many : many < 0 ? 3 : words,
    low: Math.max(low, extra.min ?? -Infinity),
    high: Math.min(high, extra.max ?? Infinity),
    has: extra.has ?? null,
    required: extra.required === true,
    type: `${TOLD[kind] ?? (kind === 'enum' ? 'u8' : kind)}${many < 0 ? '[]' : many > 0 ? `[${many}]` : ''}`,
    scalars: many < 0 ? 1 : (SCALARS[kind] ?? 1) * (many || 1),
    offset: 0, scalar: 0, bit: 0, shared: !local, at: 0,
  };
}

function entryOf(prop, name, given, types, local) {
  const leaf = leafOf(prop, name, given, local);
  if (leaf !== null) return leaf;
  const type = typeof given === 'object' ? given.is : given;
  const parts = types[type];
  if (parts === undefined) throw fault(prop, name, `has the type ${JSON.stringify(given)}, which is none of the types a field can have`);
  const leaves = Object.entries(parts).map(([part, its]) => {
    const own = leafOf(prop, name === '' ? part : `${name}.${part}`, its, local);
    if (own === null) throw fault(prop, name, `has the type "${type}", whose part ${part} is ${JSON.stringify(its)}`);
    own.part = part;
    return own;
  });
  return { name, prop, group: type, leaves, starts: typeof given === 'object' ? given.starts : undefined };
}

export function spreadGroup(entry, value, visit) {
  const { leaves } = entry;
  if (value === undefined || value === null) return;
  if (Array.isArray(value)) {
    const keys = leaves.filter((leaf) => leaf.kind === 'key');
    if (keys.length === 1 && value.every((item) => typeof item === 'string')) visit(keys[0], value);
    else value.forEach((item, i) => {
      if (leaves[i] === undefined) throw fault(entry.prop, entry.name, `has ${leaves.length} parts, not ${value.length}`);
      visit(leaves[i], item);
    });
  } else if (typeof value === 'object') {
    for (const leaf of leaves) if (value[leaf.part] !== undefined) visit(leaf, value[leaf.part]);
    for (const key in value) if (!leaves.some((leaf) => leaf.part === key)) throw fault(entry.prop, entry.name, `has no part ${key}`);
  } else visit(leaves[0], value);
}

const OPTIONS = new Set(['starts', 'min', 'max', 'has', 'required']);

export function isOneValue(schema, types) {
  if (typeof schema === 'string' || Array.isArray(schema)) return true;
  if (typeof schema.is !== 'string' && !Array.isArray(schema.is)) return false;
  const beside = Object.entries(schema).filter(([key]) => key !== 'is');
  return beside.length > 0 && beside.every(([key, value]) => OPTIONS.has(key) && !(typeof value === 'string' && (value in TYPES || value in types)));
}

export function propOf(name, facts, types, id) {
  const prop = { id, name, path: facts.path ?? name, local: facts.local === true && facts.server !== true, requires: facts.requires ?? [], server: facts.server === true, secret: facts.local === true && facts.server === true, moment: facts.moment, facts };
  const { schema } = facts;
  if (schema === undefined || schema === null) throw fault(prop, '', 'is missing');
  const locals = new Set(Array.isArray(facts.local) ? facts.local : []);
  prop.single = isOneValue(schema, types);
  prop.entries = new Map();
  if (prop.single) prop.entries.set('', entryOf(prop, '', schema, types, prop.local || locals.delete('it')));
  else for (const [field, given] of Object.entries(schema)) prop.entries.set(field, entryOf(prop, field, given, types, prop.local || locals.has(field)));
  for (const local of locals) if (!prop.entries.has(local)) throw fault(prop, local, 'is said to be local, and the schema has none of that name');
  prop.leaves = [...prop.entries.values()].flatMap((entry) => entry.leaves ?? [entry]);
  let offset = 0;
  let scalar = 0;
  prop.leaves.forEach((leaf, i) => {
    leaf.offset = offset;
    offset += leaf.words;
    leaf.at = i;
    leaf.bit = 1 << Math.min(i, 24);
    if (leaf.shared) {
      leaf.scalar = scalar;
      scalar += leaf.scalars;
    }
  });
  prop.stride = offset;
  prop.scalars = scalar;
  const single = prop.single && prop.entries.get('');
  prop.leaf = single && !single.leaves ? single : null;
  prop.group = single && single.leaves ? single : null;
  prop.plain = prop.leaf !== null && prop.leaf.many === 0 && SCALARS[prop.leaf.kind] === undefined;
  const start = (leaf, value) => { leaf.starts = value; };
  for (const entry of prop.entries.values()) if (entry.leaves) spreadGroup(entry, entry.starts, start);
  const said = facts.starts;
  if (said !== undefined) {
    if (prop.leaf) prop.leaf.starts = said;
    else if (prop.group) spreadGroup(prop.group, said, start);
    else for (const [field, value] of Object.entries(said)) {
      const entry = prop.entries.get(field);
      if (entry === undefined) throw fault(prop, field, 'has a start, and the schema has none of that name');
      if (entry.leaves) spreadGroup(entry, value, start);
      else entry.starts = value;
    }
  }
  return prop;
}

const round = (value, to) => Math.ceil(value / to) * to;

export function layOut(properties, types = {}) {
  const props = Object.entries(properties).map(([name, facts], id) => propOf(name, facts, types, id));
  if (props.length > PROPS) throw new Error(`the game and the library have ${props.length} properties: ${PROPS} is the most`);
  let empty = 64;
  let widest = 1;
  for (const prop of props) {
    let shift = PAGE_SHIFT;
    while (shift > LEAST_SHIFT && prop.stride << shift > PAGE_WORDS) shift -= 1;
    prop.shift = shift;
    prop.mask = (1 << shift) - 1;
    prop.head = Math.max(1, (1 << shift) >> 5);
    prop.marks = prop.head + (prop.stride << shift);
    prop.page = prop.marks + ((1 << shift) >> 2);
    empty = Math.max(empty, prop.page);
    widest = Math.max(widest, prop.stride);
  }
  let words = round(empty, 64);
  const take = (count) => {
    const at = words;
    words = round(words + count, 64);
    return at;
  };
  const nowhere = take(widest + 1);
  const handles = take(ROWS);
  const lists = take(Math.max(1, props.length));
  for (const prop of props) prop.table = take(ROWS >> prop.shift);
  const told = [handles, lists, props.length];
  const names = [];
  for (const prop of props) {
    names.push(prop.name);
    told.push(prop.table, prop.shift, prop.stride, prop.head, prop.marks, prop.local ? 1 : 0, prop.leaves.length);
    for (const leaf of prop.leaves) {
      names.push(leaf.name);
      told.push(KIND[leaf.kind], leaf.offset, leaf.words, leaf.many < 0 ? 0xffffffff : leaf.many);
    }
  }
  return { props, words, nowhere, nowhereMark: (nowhere + widest) * 4, handles, lists, told: Uint32Array.from(told), names: names.join('\n') };
}
