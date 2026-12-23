import { CELL, ROW_MASK, ROWS } from './layout.mjs';

const NUMBERS = 8;
const NAMES = 72;
const VERSIONS = NAMES + 64;
const LISTED = VERSIONS + 1024;
const STIRRED = LISTED + 32;
const QUEUE = STIRRED + (ROWS >> 5);
const FOUND = QUEUE + ROWS;
export const SIDE = Object.freeze({ HIGH: 0, QUEUED: 1, NUMBERS, NAMES, VERSIONS, LISTED, STIRRED, QUEUE, FOUND, WORDS: FOUND + ROWS });
const FARTHEST = 1e9;

const turned = (q, v) => {
  const [x, y, z, w] = q;
  const [a, b, c] = v;
  const tx = 2 * (y * c - z * b);
  const ty = 2 * (z * a - x * c);
  const tz = 2 * (x * b - y * a);
  return [a + w * tx + y * tz - z * ty, b + w * ty + z * tx - x * tz, c + w * tz + x * ty - y * tx];
};
const times = ([ax, ay, az, aw], [bx, by, bz, bw]) => [
  aw * bx + ax * bw + ay * bz - az * by,
  aw * by - ax * bz + ay * bw + az * bx,
  aw * bz + ax * by - ay * bx + az * bw,
  aw * bw - ax * bx - ay * by - az * bz,
];
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];

export function lineToBox(from, to, half) {
  const way = to.map((v, k) => v - from[k]);
  const past = (t) => from.map((v, k) => {
    const p = v + way[k] * t;
    return p - Math.max(-half[k], Math.min(half[k], p));
  });
  const slope = (t) => dot(past(t), way);
  const square = (t) => { const p = past(t); return dot(p, p); };
  if (dot(way, way) === 0 || slope(0) >= 0) return square(0);
  if (slope(1) <= 0) return square(1);
  let low = 0;
  let high = 1;
  for (let k = 0; k < 3; k += 1) {
    if (way[k] === 0) continue;
    for (const face of [-half[k], half[k]]) {
      const t = (face - from[k]) / way[k];
      if (t > low && t < high) {
        if (slope(t) < 0) low = t;
        else high = t;
      }
    }
  }
  const [a, b] = [slope(low), slope(high)];
  return square(b > a ? low - a * (high - low) / (b - a) : low);
}

const AXES = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];

function boxesMeet(apart, side, body) {
  const own = AXES.map((axis) => turned(body.turn, axis));
  const parted = (axis) => {
    const a = (Math.abs(axis[0]) + Math.abs(axis[1]) + Math.abs(axis[2])) * side;
    const b = own.reduce((sum, its, k) => sum + Math.abs(dot(its, axis) * body.half[k]), 0);
    return Math.abs(dot(apart, axis)) > a + b + 1e-9;
  };
  if (AXES.some(parted) || own.some(parted)) return false;
  return !AXES.some((a) => own.some((b) => parted(cross(a, b))));
}

export function plain() {
  const memory = { buffer: new ArrayBuffer(0) };
  const sideBytes = SIDE.WORDS * 4;
  let words = 0;
  let layout = null;
  let u;
  let f;
  let i;
  const views = () => {
    u = new Uint32Array(memory.buffer);
    f = new Float32Array(memory.buffer);
    i = new Int32Array(memory.buffer);
  };
  const arena = () => sideBytes / 4;
  const grow = (wanted) => {
    const next = Math.ceil(wanted / 64) * 64;
    if (next <= words) return;
    const old = new Uint8Array(memory.buffer);
    memory.buffer = new ArrayBuffer(sideBytes + next * 4 + next / 64);
    new Uint8Array(memory.buffer).set(old.subarray(0, sideBytes + words * 4));
    new Uint8Array(memory.buffer, sideBytes + next * 4).fill(1);
    words = next;
    views();
  };
  const address = (prop, row) => {
    const page = u[arena() + prop.table + (row >> prop.shift)];
    if (page === 0) return -1;
    const nth = row & prop.mask;
    if (!((u[arena() + page + (nth >> 5)] >>> (nth & 31)) & 1)) return -1;
    return arena() + page + prop.head + nth * prop.stride;
  };
  const own = (row) => {
    const at = address(layout.at, row);
    if (at < 0) return null;
    const spot = [0, 1, 2].map((k) => i[at + 2 + k] * CELL + f[at + 5 + k]);
    const rest = layout.rest ? address(layout.rest, row) : -1;
    if (rest >= 0) for (let k = 0; k < 3; k += 1) spot[k] += f[rest + k];
    const turning = layout.rotation ? address(layout.rotation, row) : -1;
    return { space: u[at], parent: u[at + 1], spot, turn: turning < 0 ? [0, 0, 0, 1] : [3, 4, 5, 6].map((k) => f[turning + k]) };
  };
  const placed = (row) => {
    let its = own(row);
    if (its === null) return null;
    let { space, parent, spot, turn } = its;
    for (let k = 0; k < 32; k += 1) {
      if (parent === 0) return { space, at: spot, turn };
      if (u[arena() + layout.handles + (parent & ROW_MASK)] !== parent) return null;
      its = own(parent & ROW_MASK);
      if (its === null) return null;
      const went = turned(its.turn, spot);
      spot = its.spot.map((v, axis) => v + went[axis]);
      turn = times(its.turn, turn);
      ({ space, parent } = its);
    }
    return null;
  };
  return {
    memory,
    memory_begin(wanted) {
      words = 0;
      memory.buffer = new ArrayBuffer(sideBytes);
      grow(wanted);
    },
    memory_grow: grow,
    memory_define(told, names) {
      const by = new Map();
      let at = 3;
      let line = 0;
      const lines = names.split('\n');
      for (let id = 0; id < told[2]; id += 1) {
        const [table, shift, stride, head, marks, , fields] = told.subarray(at, at + 7);
        by.set(lines[line], { table, shift, stride, head, marks, mask: (1 << shift) - 1 });
        line += 1 + fields;
        at += 7 + fields * 4;
        by.set(id, by.get(lines[line - 1 - fields]));
      }
      layout = { handles: told[0], by, at: by.get('at'), rotation: by.get('rotation'), size: by.get('size'), rest: by.get('bone/rest') };
      return true;
    },
    memory_arena: () => sideBytes,
    memory_words: () => words,
    memory_dirty: () => sideBytes + words * 4,
    memory_side: () => 0,
    memory_tell: () => 0,
    memory_find(shape, withNames, without) {
      for (let k = 0; k < u[SIDE.QUEUED]; k += 1) u[SIDE.STIRRED + (u[SIDE.QUEUE + k] >> 5)] = 0;
      u[SIDE.QUEUED] = 0;
      if (!layout.at) return 0;
      const n = new Float64Array(memory.buffer, NUMBERS * 4, 32);
      const names = Array.from(u.subarray(NAMES, NAMES + withNames + without), (id) => layout.by.get(id));
      let found = 0;
      for (let row = 1; row < u[0]; row += 1) {
        if (address(layout.at, row) < 0 || !names.every((prop, k) => address(prop, row) >= 0 === k < withNames)) continue;
        const body = placed(row);
        if (body === null || body.space !== n[0] || !body.at.every((v) => Math.abs(v) < FARTHEST)) continue;
        const sized = layout.size ? address(layout.size, row) : -1;
        body.half = sized < 0 ? [0.5, 0.5, 0.5] : [0, 1, 2].map((k) => Math.abs(f[sized + k]) / 2);
        const from = [n[1] - body.at[0], n[2] - body.at[1], n[3] - body.at[2]];
        let meets;
        if (shape === 0) meets = dot(from, from) <= n[4] * n[4];
        else if (shape === 1) {
          const back = [-body.turn[0], -body.turn[1], -body.turn[2], body.turn[3]];
          const to = [n[4] - body.at[0], n[5] - body.at[1], n[6] - body.at[2]];
          meets = lineToBox(turned(back, from), turned(back, to), body.half) <= n[7] * n[7];
        } else meets = boxesMeet(from.map((v) => v + n[4] / 2), n[4] / 2, body);
        if (meets) u[FOUND + found++] = row;
      }
      return found;
    },
  };
}
