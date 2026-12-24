export const RAW = Symbol("raw");
export const ROW = Symbol("row");

export const isMap = (v) => v !== null && typeof v === "object" && !Array.isArray(v) && !ArrayBuffer.isView(v);

export function plain(v, clipOf = null) {
  if (v === null || typeof v !== "object") {
    if (typeof v === "function") return clipOf ? clipOf(v) : undefined;
    return v;
  }
  const row = v[ROW];
  if (row) return row.name;
  const raw = v[RAW] ?? v;
  if (Array.isArray(raw)) {
    const out = new Array(raw.length);
    for (let i = 0; i < raw.length; i++) out[i] = plain(raw[i], clipOf) ?? null;
    return out;
  }
  if (ArrayBuffer.isView(raw)) return raw.slice();
  if (raw instanceof Date) return raw.toISOString();
  if (raw instanceof Map) return plain(Object.fromEntries(raw), clipOf);
  if (raw instanceof Set) return plain([...raw], clipOf);
  const out = {};
  for (const key of Object.keys(raw)) {
    const one = plain(raw[key], clipOf);
    if (one !== undefined) out[key] = one;
  }
  return out;
}

export function same(a, b) {
  if (a === b) return true;
  if (a === null || b === null || typeof a !== "object" || typeof b !== "object") return a !== a && b !== b;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  if (Array.isArray(a) || ArrayBuffer.isView(a)) {
    if (a.length !== b.length) return false;
    for (let i = 0; i < a.length; i++) if (!same(a[i], b[i])) return false;
    return true;
  }
  let n = 0;
  for (const key in a) {
    if (!Object.hasOwn(b, key) || !same(a[key], b[key])) return false;
    n++;
  }
  for (const key in b) n--;
  return n === 0;
}

export function valueAt(data, path) {
  let at = data, from = 0;
  for (;;) {
    if (at === null || typeof at !== "object") return undefined;
    const to = path.indexOf(".", from);
    if (to < 0) return at[from === 0 ? path : path.slice(from)];
    at = at[path.slice(from, to)];
    from = to + 1;
  }
}

export function putAt(data, path, value) {
  const keys = path.split(".");
  let at = data;
  for (let i = 0; i < keys.length - 1; i++) {
    const next = at[keys[i]];
    at = next !== null && typeof next === "object" ? next : (at[keys[i]] = {});
  }
  const last = keys[keys.length - 1];
  if (value === undefined) delete at[last];
  else at[last] = value;
}

export const rootOf = (path) => {
  const dot = path.indexOf(".");
  return dot < 0 ? path : path.slice(0, dot);
};

export const twoOf = (path) => {
  const dot = path.indexOf(".");
  if (dot < 0) return path;
  const next = path.indexOf(".", dot + 1);
  return next < 0 ? path : path.slice(0, next);
};

export function hashOf(text, seed = 2166136261) {
  let h = seed >>> 0;
  for (let i = 0; i < text.length; i++) h = Math.imul(h ^ text.charCodeAt(i), 16777619);
  h ^= h >>> 15;
  h = Math.imul(h, 2246822519);
  h ^= h >>> 13;
  return h >>> 0;
}

export function mixed(a, b, c) {
  let h = Math.imul(a ^ 0x9e3779b9, 0x85ebca6b) ^ Math.imul(b + 0x7f4a7c15, 0xc2b2ae35) ^ Math.imul(c + 0x165667b1, 0x27d4eb2f);
  h ^= h >>> 15; h = Math.imul(h, 0x2c1b3c6d);
  h ^= h >>> 12; h = Math.imul(h, 0x297a2d39);
  return (h ^ (h >>> 15)) >>> 0;
}
