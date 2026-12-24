const START = 1024;

export class Row {
  constructor(num, serial, id, kind, place, data) {
    this.num = num;
    this.serial = serial;
    this.id = id;
    this.name = id;
    this.kind = kind;
    this.place = place;
    this.data = data;
    this.parent = null;
    this.children = [];
    this.alive = true;
    this.told = false;
    this.strode = false;
    this.laid = false;
    this.placed = false;
    this.local = false;
    this.runs = true;
    this.audience = data.audience ?? "near";
    this.authored = null;
    this.handle = null;
    this.session = null;
    this.mounts = [];
    this.asleep = 0;
    this.log = null;
    this.edits = null;
    this.stamps = null;
    this.poseEdited = false;
    this.movedAt = -1;
    this.glideAt = 0;
    this.glideSpan = 1;
    this.gliding = false;
    this.asked = 0;
    this.touch = null;
    this.liquid = null;
    this.latch = null;
    this.dieAt = Infinity;
    this.dieEntry = null;
    this.timers = null;
    this.cell = null;
    this.stale = false;
    this.tagged = null;
    this.tweens = null;
    this.health = null;
    this.account = null;
    this.input = null;
    this.controls = null;
    this.controller = null;
    this.draws = 0;
    this.drawTick = -1;
    this.euler = null;
    this.poseView = null;
    this.eulerView = null;
    this.line = null;
    this.scatter = null;
    this.brood = null;
  }
}

export class Columns {
  constructor() {
    this.room = START;
    this.feet = new Float64Array(START * 3);
    this.turn = new Float64Array(START * 4);
    this.size = new Float64Array(START * 3).fill(1);
    this.velocity = new Float64Array(START * 3);
    this.spin = new Float64Array(START * 3);
    this.drawnFeet = new Float64Array(START * 3);
    this.drawnTurn = new Float64Array(START * 4);
    this.fromFeet = new Float64Array(START * 3);
    this.fromTurn = new Float64Array(START * 4);
  }

  hold(num) {
    if (num < this.room) return;
    let room = this.room;
    while (room <= num) room *= 2;
    for (const [name, wide] of [["feet", 3], ["turn", 4], ["size", 3], ["velocity", 3], ["spin", 3], ["drawnFeet", 3], ["drawnTurn", 4], ["fromFeet", 3], ["fromTurn", 4]]) {
      const next = new Float64Array(room * wide);
      next.set(this[name]);
      this[name] = next;
    }
    this.room = room;
  }

  clear(num) {
    const a = num * 3, b = num * 4;
    for (let i = 0; i < 3; i++) {
      this.feet[a + i] = 0; this.size[a + i] = 1; this.velocity[a + i] = 0; this.spin[a + i] = 0; this.drawnFeet[a + i] = 0; this.fromFeet[a + i] = 0;
    }
    for (let i = 0; i < 4; i++) {
      const v = i === 3 ? 1 : 0;
      this.turn[b + i] = v; this.drawnTurn[b + i] = v; this.fromTurn[b + i] = v;
    }
  }
}

const CELL = 16;
const keyOf = (x, z) => (Math.floor(x / CELL) + 0x8000) * 0x10000 + (Math.floor(z / CELL) + 0x8000);

export class Grid {
  constructor() {
    this.cells = new Map();
    this.size = 0;
  }

  put(row, x, z) {
    const key = keyOf(x, z);
    if (row.cell !== null) {
      if (row.cell.key === key && row.cell.grid === this) return;
      row.cell.grid.drop(row);
    }
    let cell = this.cells.get(key);
    if (!cell) this.cells.set(key, (cell = { key, grid: this, rows: new Set() }));
    cell.rows.add(row);
    row.cell = cell;
    this.size++;
  }

  drop(row) {
    if (row.cell === null) return;
    row.cell.rows.delete(row);
    if (row.cell.rows.size === 0) this.cells.delete(row.cell.key);
    this.size--;
    row.cell = null;
  }

  spanOf(radius) {
    const n = Math.ceil((radius * 2) / CELL) + 1;
    return n * n;
  }

  around(x, z, radius, out) {
    const x0 = Math.floor((x - radius) / CELL), x1 = Math.floor((x + radius) / CELL), z0 = Math.floor((z - radius) / CELL), z1 = Math.floor((z + radius) / CELL);
    if ((x1 - x0 + 1) * (z1 - z0 + 1) > this.cells.size) {
      for (const cell of this.cells.values()) for (const row of cell.rows) out.push(row);
      return out;
    }
    for (let i = x0; i <= x1; i++) for (let j = z0; j <= z1; j++) {
      const cell = this.cells.get((i + 0x8000) * 0x10000 + (j + 0x8000));
      if (cell) for (const row of cell.rows) out.push(row);
    }
    return out;
  }
}

export class Due {
  constructor() { this.heap = []; this.count = 0; }

  add(at, what) {
    const one = { at, turn: this.count++, what, off: false }, heap = this.heap;
    let i = heap.length;
    heap.push(one);
    while (i > 0) {
      const up = (i - 1) >> 1;
      if (before(heap[up], one)) break;
      heap[i] = heap[up];
      i = up;
    }
    heap[i] = one;
    return one;
  }

  take(now) {
    const heap = this.heap;
    while (heap.length > 0) {
      const first = heap[0];
      if (!first.off && first.at > now) return null;
      const last = heap.pop();
      if (heap.length > 0) this.sink(last);
      if (!first.off) { first.off = true; return first; }
    }
    return null;
  }

  sink(one) {
    const heap = this.heap, n = heap.length;
    let i = 0;
    for (;;) {
      let next = 2 * i + 1;
      if (next >= n) break;
      if (next + 1 < n && before(heap[next + 1], heap[next])) next++;
      if (before(one, heap[next])) break;
      heap[i] = heap[next];
      i = next;
    }
    heap[i] = one;
  }
}

const before = (a, b) => a.at < b.at || (a.at === b.at && a.turn < b.turn);
