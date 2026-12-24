export const desk = {
  engine: null, tick: 0, kit: null, world: null, site: null, page: null, place: null,
  limits: {}, features: new Set(), frame: 0, time: 0, dt: 0, wide: 1, high: 1, ratio: 1, quality: "high", ready: false,
};

const free = { buffer: [], texture: [], program: [], group: [], batch: [] };
const next = { buffer: 16, texture: 16, program: 16, group: 16, batch: 1 };
const DROPS = { buffer: 0, texture: 1, program: 2, group: 3 };
export const newId = (kind) => free[kind].pop() ?? next[kind]++;
export function dropId(kind, id) {
  if (!id) return;
  if (kind in DROPS) desk.engine.draw_drop(DROPS[kind], id);
  free[kind].push(id);
}

const told = new Set();
export const faults = [];
export function tell(error, where) {
  const its = error instanceof Error ? error : new Error(String(error)), key = where + "\n" + its.message;
  if (told.has(key)) return;
  told.add(key);
  faults.push({ where, message: its.message, stack: its.stack });
  if (desk.world?.fault) desk.world.fault({ script: where, hook: "draw", message: its.message, error: its });
  else console.error(where + ": " + its.message, its);
}

export const bytesOf = (view) => (view instanceof Uint8Array ? view : ArrayBuffer.isView(view) ? new Uint8Array(view.buffer, view.byteOffset, view.byteLength) : new Uint8Array(view));

export class Budget {
  constructor(ms) { this.end = performance.now() + ms; this.used = 0; }
  renew(ms) { this.end = performance.now() + ms; this.used = 0; }
  has() { return this.used++ === 0 || performance.now() < this.end; }
}

export class List {
  constructor(Type, room, wide = 1) { this.Type = Type; this.wide = wide; this.data = new Type(room * wide); this.free = []; this.count = 0; this.low = Infinity; this.high = 0; this.grew = true; this.turns = null; this.turn = 0; }
  take() {
    const at = this.free.length ? this.free.pop() : this.count++;
    if (at * this.wide >= this.data.length) this.grow(at + 1);
    return at;
  }
  grow(least) { const more = new this.Type(Math.max(this.data.length * 2, least * this.wide)); more.set(this.data); this.data = more; this.grew = true; }
  give(at) { this.free.push(at); }
  touch(at) { if (at < this.low) this.low = at; if (at >= this.high) this.high = at + 1; if (this.turns !== null) { if (at >= this.turns.length) this.follow(); this.turns[at] = ++this.turn; } }
  follow() { const more = new Uint32Array(this.data.length / this.wide); if (this.turns) more.set(this.turns); this.turns = more; return more; }
  sent() { this.low = Infinity; this.high = 0; this.grew = false; }
}
