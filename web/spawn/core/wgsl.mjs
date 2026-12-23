import { ROW_MASK } from './layout.mjs';
import { byName, planned, props } from './memory.mjs';

const AXES = ['x', 'y', 'z', 'w'];
const HUES = ['l', 'c', 'h'];
const plain = (name) => name.replace(/[/.]/g, '_');
const float = (at, offset = 0) => `bitcast<f32>(fields_[${at} + ${offset}u])`;
const floats = (at, count, from = 0) => Array.from({ length: count }, (_, k) => float(at, from + k)).join(', ');
const axisOf = (at, axis) => `(f32(bitcast<i32>(fields_[${at} + ${2 + axis}u])) * 8.0 + ${float(at, 5 + axis)})`;

const TYPES = { bool: 'f32', thing: 'Thing', vec2: 'vec2f', vec3: 'vec3f', position: 'vec3f', rotation: 'vec4f', u32: 'u32', color: 'vec3f', vec4: 'vec4f', quat: 'vec4f' };

function valueOf(kind, at) {
  switch (kind) {
    case 'text': return null;
    case 'f32': case 'time': case 'since': return float(at);
    case 'i32': case 'i8': case 'i16': return `f32(bitcast<i32>(fields_[${at}]))`;
    case 'bool': return `f32(min(fields_[${at}], 1u))`;
    case 'thing': return `thing_of_(fields_[${at}])`;
    case 'vec2': return `vec2f(${floats(at, 2)})`;
    case 'rotation': return `select(vec4f(${floats(at, 4, 3)}), vec4f(0.0, 0.0, 0.0, 1.0), all(vec4f(${floats(at, 4, 3)}) == vec4f(0.0)))`;
    case 'u32': return `fields_[${at}]`;
    case 'vec3': case 'color': return `vec3f(${floats(at, 3)})`;
    case 'vec4': case 'quat': return `vec4f(${floats(at, 4)})`;
    case 'position': return `vec3f(${[0, 1, 2].map((axis) => axisOf(at, axis)).join(', ')})`;
    default: return `f32(fields_[${at}])`;
  }
}

function partOf(leaf, part, at) {
  const { kind } = leaf;
  const axis = AXES.indexOf(part);
  if (['vec2', 'vec3', 'vec4', 'quat'].includes(kind)) return axis >= 0 && axis < leaf.size ? ['f32', float(at, axis)] : null;
  if (kind === 'color') return HUES.includes(part) ? ['f32', float(at, HUES.indexOf(part))] : null;
  if (kind === 'rotation') {
    if (part === 'quat') return ['vec4f', `vec4f(${floats(at, 4, 3)})`];
    return axis >= 0 && axis < 3 ? ['f32', float(at, axis)] : null;
  }
  if (kind !== 'position') return null;
  if (part === 'space') return ['f32', `f32(fields_[${at}])`];
  if (part === 'parent') return ['Thing', `thing_of_(fields_[${at} + 1u])`];
  if (part === 'cell') return ['vec3i', `bitcast<vec3i>(vec3u(fields_[${at} + 2u], fields_[${at} + 3u], fields_[${at} + 4u]))`];
  if (part === 'spot') return ['vec3f', `vec3f(${floats(at, 3, 5)})`];
  return axis >= 0 && axis < 3 ? ['f32', axisOf(at, axis)] : null;
}

function leafText(name, prop, leaf, part) {
  const word = `${plain(prop.name)}_word_(k) + ${leaf.offset}u`;
  if (leaf.many !== 0 && part === 'count') return `fn ${name}(k: Thing) -> f32 { return ${leaf.many > 0 ? `${leaf.many}.0` : `f32(fields_[${word}])`}; }\n`;
  const said = part === '' ? [TYPES[leaf.kind] ?? 'f32', valueOf(leaf.kind, 'a')] : partOf(leaf, part, 'a');
  if (said === null || said[1] === null) return null;
  const [type, value] = said;
  if (leaf.many === 0) return `fn ${name}(k: Thing) -> ${type} { let a = ${word}; return ${value}; }\n`;
  if (leaf.many > 0) return `fn ${name}(k: Thing, i: u32) -> ${type} { let a = ${word} + min(i, ${leaf.many - 1}u) * ${leaf.size}u; return ${value}; }\n`;
  return `fn ${name}(k: Thing, i: u32) -> ${type} { let l = ${word}; let a = select(0u, fields_[l + 1u] + i * ${leaf.size}u, i < fields_[l]); return ${value}; }\n`;
}

const hasText = (name, prop) => `fn ${name}(k: Thing) -> bool { let p = fields_[${prop.table}u + (k.row >> ${prop.shift}u)]; let n = k.row & ${prop.mask}u; return p != 0u && ((fields_[p + (n >> 5u)] >> (n & 31u)) & 1u) != 0u; }\n`;

const FIXED = {
  has: () => `fn has(k: Thing) -> bool { return k.row != 0u && fields_[${planned().handles}u + k.row] != 0u; }\n`,
  thing_of_: () => `fn thing_of_(h: u32) -> Thing { let r = h & ${ROW_MASK}u; return Thing(select(0u, r, h != 0u && fields_[${planned().handles}u + r] == h)); }\n`,
  space_: () => (byName.has('at')
    ? 'fn space_(k: Thing) -> u32 { var on = k; for (var i = 0u; i < 32u; i++) { let a = at_word_(on); if (fields_[a + 1u] == 0u) { return fields_[a]; } on = thing_of_(fields_[a + 1u]); } return 0u; }\n'
    : 'fn space_(k: Thing) -> u32 { return 0u; }\n'),
  turn_: () => (byName.has('rotation')
    ? `fn turn_(k: Thing) -> vec4f { let a = rotation_word_(k); let q = vec4f(${floats('a', 4, 3)}); return select(q, vec4f(0.0, 0.0, 0.0, 1.0), all(q == vec4f(0.0))); }\n`
    : 'fn turn_(k: Thing) -> vec4f { return vec4f(0.0, 0.0, 0.0, 1.0); }\n'),
  spin_: () => 'fn spin_(q: vec4f, v: vec3f) -> vec3f { let t = 2.0 * cross(q.xyz, v); return v + q.w * t + cross(q.xyz, t); }\n',
  turned_: () => (byName.has('at')
    ? 'fn turned_(k: Thing) -> vec4f { var q = turn_(k); var on = k; for (var i = 0u; i < 32u; i++) { let h = fields_[at_word_(on) + 1u]; if (h == 0u) { break; } on = thing_of_(h); let p = turn_(on); q = vec4f(p.w * q.xyz + q.w * p.xyz + cross(p.xyz, q.xyz), p.w * q.w - dot(p.xyz, q.xyz)); } return q; }\n'
    : 'fn turned_(k: Thing) -> vec4f { return turn_(k); }\n'),
  rest_: () => (byName.has('bone/rest')
    ? `fn rest_(k: Thing) -> vec3f { let a = bone_rest_word_(k); return vec3f(${floats('a', 3)}); }\n`
    : 'fn rest_(k: Thing) -> vec3f { return vec3f(0.0); }\n'),
  place_: () => (byName.has('at')
    ? `fn place_(k: Thing, origin: vec3i) -> vec3f { var on = k; var p = vec3f(0.0); for (var i = 0u; i < 33u; i++) { let a = at_word_(on); let c = bitcast<vec3i>(vec3u(fields_[a + 2u], fields_[a + 3u], fields_[a + 4u])) * 8; let s = vec3f(${floats('a', 3, 5)}) + rest_(on) + p; if (fields_[a + 1u] == 0u) { return vec3f(c - origin) + s; } on = thing_of_(fields_[a + 1u]); p = spin_(turn_(on), vec3f(c) + s); } return p; }\n`
    : 'fn place_(k: Thing, origin: vec3i) -> vec3f { return vec3f(-origin); }\n'),
  sized_: () => (byName.has('size')
    ? `fn sized_(k: Thing) -> vec3f { let a = size_word_(k); return select(vec3f(1.0), vec3f(${floats('a', 3)}), has_size(k)); }\n`
    : 'fn sized_(k: Thing) -> vec3f { return vec3f(1.0); }\n'),
  tone_: () => (byName.has('color')
    ? `fn tone_(k: Thing) -> vec4f { let a = color_word_(k); return vec4f(${floats('a', 3)}, select(0.0, 1.0, has_color(k))); }\n`
    : 'fn tone_(k: Thing) -> vec4f { return vec4f(0.0); }\n'),
};

export function wgslOf(name) {
  if (Object.hasOwn(FIXED, name)) return FIXED[name]();
  for (const prop of props) {
    const own = plain(prop.name);
    if (name === `has_${own}`) return hasText(name, prop);
    if (!name.startsWith(own)) continue;
    const rest = name.slice(own.length);
    if (rest === '_word_') return `fn ${name}(k: Thing) -> u32 { return fields_[${prop.table}u + (k.row >> ${prop.shift}u)] + ${prop.head}u + (k.row & ${prop.mask}u) * ${prop.stride}u; }\n`;
    for (const leaf of prop.leaves) {
      const lead = leaf.name === '' ? '' : `_${plain(leaf.name)}`;
      if (!rest.startsWith(lead)) continue;
      const after = rest.slice(lead.length);
      if (after !== '' && after[0] !== '_') continue;
      const text = leafText(name, prop, leaf, after.slice(1));
      if (text !== null) return text;
    }
    if (rest !== '_count' && rest !== '_k') continue;
    prop.listed = true;
    prop.listedAt = -1;
    const list = planned().lists + prop.id;
    return rest === '_count'
      ? `fn ${name}() -> u32 { return fields_[fields_[${list}u]]; }\n`
      : `fn ${name}(i: u32) -> Thing { let l = fields_[${list}u]; return Thing(select(0u, fields_[l + 1u + i], i < fields_[l])); }\n`;
  }
  return null;
}
