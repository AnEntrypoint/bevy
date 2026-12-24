const CELL = 8;
const VECS = { vec2f: 2, vec3f: 3, vec4f: 4, quat: 4 };
const INTS = new Set(['i8', 'i16', 'i32']);
const UINTS = new Set(['u8', 'u16', 'u32', 'bool', 'player']);
const PLACE = [{ name: 'space', kind: 'i32', n: 1 }, { name: 'in', kind: 'thing', n: 1 }, { name: 'xyz', kind: 'f64', n: 3 }];

function columns(prop, field) {
  if (Array.isArray(field.type)) return { cols: [{ kind: 'u8', n: 1 }], words: 1, read: 'u' };
  const [, base, , many] = /^([a-z]+\d*f?)(\[(\d*)\])?$/.exec(field.type) ?? [];
  const list = field.type.endsWith('[]');
  const count = many ? Number(many) : 1;
  if (base === 'position' && !list) return { cols: Array.from({ length: count }, (_, i) => PLACE.map((col) => ({ ...col, name: count > 1 ? `${i}.${col.name}` : col.name }))).flat(), read: 'place', count };
  if (base === 'time' && !list) return { cols: [{ kind: 'time', n: count }], read: 'time', count };
  if (VECS[base] && !list) return { cols: [{ kind: 'f32', n: VECS[base] * count }], read: 'f' };
  if (VECS[base]) return { cols: [{ kind: 'f32', n: 1 }], list: true, wide: VECS[base] };
  const kind = base === 'enum' ? 'u8' : base;
  const known = kind === 'f32' || INTS.has(kind) || UINTS.has(kind) || kind === 'u8' || kind === 'text' || kind === 'thing' || (list && (kind === 'time' || kind === 'position'));
  if (!known || (list && kind === 'position')) throw new Error(`${prop.name}.${field.name}: a field of type "${field.type}" cannot be shared between players`);
  if (list) return { cols: [{ kind, n: 1 }], list: true, wide: 1 };
  return { cols: [{ kind, n: count }], read: kind === 'f32' ? 'f' : INTS.has(kind) ? 'i' : kind === 'text' ? 'text' : 'u' };
}

export function adapt(source) {
  const { views } = source;
  const adapted = source.props.filter((prop) => !prop.local).map((prop) => {
    const spots = [];
    const lists = new Map();
    const fields = prop.fields.filter((field) => !field.local).map((field) => {
      const told = columns(prop, field);
      const from = spots.length;
      if (told.list) {
        lists.set(from, { field, wide: told.wide });
        spots.push(['list', 0]);
      } else if (told.read === 'place') {
        for (let i = 0; i < told.count; i += 1) for (let part = 0; part < 5; part += 1) spots.push([part === 0 ? 'i' : part === 1 ? 'u' : 'far', field.offset + i * CELL + part]);
      } else {
        const step = told.read === 'time' ? 3 : 1;
        for (let i = 0; i < told.cols[0].n; i += 1) spots.push([told.read, field.offset + i * step]);
      }
      return { name: field.name, list: told.list === true, cols: told.cols };
    });
    return { id: prop.id, name: prop.name, server: prop.server === true, secret: prop.secret === true, fields, spots, lists };
  });

  const take = (word, read) => {
    if (read === 'f') return views.f[word];
    if (read === 'u') return views.u[word];
    if (read === 'i') return views.i[word];
    if (read === 'far') return views.i[word] * CELL + views.f[word + 3];
    if (read === 'time') return source.timeOf(word);
    return 0;
  };
  const give = (word, read, value) => {
    if (read === 'f') views.f[word] = value;
    else if (read === 'u') views.u[word] = value;
    else if (read === 'i') views.i[word] = value;
    else if (read === 'time') source.setTime(word, value);
    else if (read === 'text') source.setText(word, value);
    else if (read === 'far') {
      const cell = Math.floor(value / CELL);
      views.i[word] = cell;
      views.f[word + 3] = value - cell * CELL;
    }
  };

  return {
    props: () => adapted,
    rows: () => source.rows(),
    drain: (visit) => source.drain(visit),
    makeThing: (block) => source.makeThing(source.blocks[block]?.key ?? null),
    perOf: (block) => {
      const its = source.blocks?.[block];
      return its?.per ? { key: its.key, keep: its.keep ?? 'player', private: its.private === true } : null;
    },
    refill: (row) => source.refill(row),
    attach: (id, row) => source.attach(id, row),
    detach: (id, row) => source.detach(id, row),
    wrote: (id, row) => source.wrote(id, row),
    end: (row) => source.end(row),
    restart: (keeps) => source.restart(keeps),
    now: () => source.now(),
    scale: () => source.scale?.() ?? 1,
    setScale: (scale) => source.setScale?.(scale),
    shiftClock: (seconds) => source.shiftClock(seconds),
    refOf: (row) => source.handleOf(row),
    rowOfRef: (ref) => source.rowOfHandle(ref),
    rowOfThing: (thing) => source.rowOfThing(thing),
    keyOf: (row) => source.keyOf(row),
    count: (group, most) => source.count?.(group, most),
    load: (prop, row, out) => {
      const base = source.address(prop.id, row);
      for (let i = 0; i < prop.spots.length; i += 1) out[i] = take(base + prop.spots[i][1], prop.spots[i][0]);
    },
    scalar: (prop, row, i) => take(source.address(prop.id, row) + prop.spots[i][1], prop.spots[i][0]),
    text: (prop, row, i) => source.textOf(source.address(prop.id, row) + prop.spots[i][1]),
    store: (prop, row, first, n, values) => {
      const base = source.address(prop.id, row);
      for (let i = 0; i < n; i += 1) give(base + prop.spots[first + i][1], prop.spots[first + i][0], values[i]);
    },
    list: (prop, row, first) => {
      const { field, wide } = prop.lists.get(first);
      const items = source.listOf(source.address(prop.id, row) + field.offset, field);
      return wide === 1 ? items : Array.from(items).flat();
    },
    storeList: (prop, row, first, items) => {
      const { field, wide } = prop.lists.get(first);
      const whole = wide === 1 ? items : Array.from({ length: items.length / wide }, (_, i) => items.slice(i * wide, (i + 1) * wide));
      source.setList(source.address(prop.id, row) + field.offset, field, whole);
    },
  };
}
