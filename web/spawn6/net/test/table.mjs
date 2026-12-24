import { roomOf, Table } from '../../../spawn/net/test/table.mjs';
import { createRooms } from '../index.mjs';

export { Table };

const clone = (value) => (value === undefined ? undefined : structuredClone(value));

export const database = () => {
  const rooms = new Map();
  const asked = (result) => {
    const request = { result };
    queueMicrotask(() => {
      request.onupgradeneeded?.();
      request.onsuccess?.();
    });
    return request;
  };
  const store = { get: (key) => asked(rooms.get(key)), put: (value, key) => rooms.set(key, structuredClone(value)), delete: (key) => rooms.delete(key) };
  return { rooms, open: () => asked({ createObjectStore() {}, transaction: () => ({ objectStore: () => store }) }) };
};

export class WorldDouble {
  constructor(files) {
    this.files = files;
    this.byId = new Map();
    this.free = [];
    this.next = 1;
    this.sinks = [];
    this.columns = { feet: new Float64Array(9000), turn: new Float64Array(12000), velocity: new Float64Array(9000), spin: new Float64Array(9000) };
    this.batch = { remote: false, spawned: [], destroyed: [], moved: [], changed: [], events: [] };
    this.heard = [];
    this.reassigns = 0;
    this.add('@world', 'world', { state: {} }, null);
    this.add('@place/main', 'place', { state: {} }, 'main');
    this.lay();
  }

  add(key, kind, data, place) {
    const num = kind === 'world' ? 0 : this.free.pop() ?? this.next++;
    const row = { num, id: kind === 'place' ? key.slice(7) : key, kind, place, parent: null, children: [], data: clone(data), audience: data.audience ?? 'near', local: false, alive: true };
    this.byId.set(key, row);
    if (typeof data.parent === 'string') row.parent = this.byId.get(data.parent) ?? null;
    this.columns.feet.set(data.feetPosition ?? [0, 0, 0], num * 3);
    this.columns.turn.set(data.rotation ?? [0, 0, 0, 1], num * 4);
    this.columns.velocity.fill(0, num * 3, num * 3 + 3);
    this.columns.spin.fill(0, num * 3, num * 3 + 3);
    return row;
  }

  lay() {
    for (const [id, spec] of Object.entries(this.files)) if (!this.byId.has(id)) this.add(id, 'object', spec, 'main');
  }

  subscribe(sink) { this.sinks.push(sink); }
  row(id) { return this.byId.get(id) ?? null; }
  feetOf(id) { const { num } = this.row(id); return [...this.columns.feet.subarray(num * 3, num * 3 + 3)]; }
  poseOf(row, out) {
    out.set(this.columns.feet.subarray(row.num * 3, row.num * 3 + 3));
    out.set(this.columns.turn.subarray(row.num * 4, row.num * 4 + 4), 3);
  }

  recordOf(row) {
    return { op: 'spawn', id: row.id, spec: { ...clone(row.data), feetPosition: [...this.columns.feet.subarray(row.num * 3, row.num * 3 + 3)] } };
  }

  snapshot() {
    const records = [];
    for (const [key, row] of this.byId) {
      if (row.kind === 'world' || row.kind === 'place') records.push({ op: 'set', id: key, path: 'state', value: clone(row.data.state) });
      else if (row.kind === 'object' && row.audience !== 'local') records.push(this.recordOf(row));
    }
    return records;
  }

  save() { return clone(this.snapshot()); }
  restore(kept) { this.apply([{ op: 'reset' }, ...kept]); }

  end(id) {
    const row = this.byId.get(id);
    if (!row) return null;
    this.byId.delete(id);
    row.alive = false;
    this.free.push(row.num);
    return row;
  }

  put(row, path, value, delta) {
    const parts = path.split('.');
    const last = parts.pop();
    let at = row.data;
    for (const part of parts) at = at[part] ??= {};
    const next = delta === undefined ? clone(value) : (typeof at[last] === 'number' ? at[last] : 0) + delta;
    if (next === undefined) delete at[last];
    else at[last] = next;
    if (path === 'parent') row.parent = this.byId.get(next) ?? null;
    return next;
  }

  get(id, path) { return path.split('.').reduce((at, part) => at?.[part], this.row(id)?.data); }

  spawn(spec) {
    const row = this.add(this.rooms.newId(), 'object', spec, 'main');
    this.batch.spawned.push(row);
    return row.id;
  }

  destroy(id) {
    const row = this.end(id);
    if (row) this.batch.destroyed.push(row);
  }

  write(id, path, value) {
    const row = this.row(id);
    const old = this.get(id, path);
    const delta = !this.rooms.runs(row) && typeof old === 'number' && typeof value === 'number' ? value - old : undefined;
    this.put(row, path, value);
    this.batch.changed.push({ row, path, value: clone(value), delta });
  }

  move(id, feet, velocity = [0, 0, 0]) {
    const row = this.row(id);
    this.columns.feet.set(feet, row.num * 3);
    this.columns.velocity.set(velocity, row.num * 3);
    if (!this.batch.moved.includes(row)) this.batch.moved.push(row);
  }

  step() {
    const { batch } = this;
    if (batch.spawned.length + batch.destroyed.length + batch.moved.length + batch.changed.length === 0) return;
    for (const sink of this.sinks) sink(batch);
    for (const list of [batch.spawned, batch.destroyed, batch.moved, batch.changed]) list.length = 0;
  }

  apply(records) {
    const { feet, turn, velocity, spin } = this.columns;
    for (const record of records) {
      if (record.op === 'reset') {
        for (const [id, row] of [...this.byId]) if (row.kind === 'object' && row.audience !== 'local') this.end(id);
        for (const key of ['@world', '@place/main']) this.byId.get(key).data.state = {};
      } else if (record.op === 'spawn') {
        this.end(record.id);
        this.add(record.id, 'object', record.spec, 'main');
      } else if (record.op === 'destroy') this.end(record.id);
      else if (record.op === 'set') {
        const row = this.row(record.id);
        if (row) this.put(row, record.path, record.value, record.delta);
      } else if (record.op === 'pose') {
        const row = this.row(record.id);
        if (!row) continue;
        feet.set(record.feet, row.num * 3);
        turn.set(record.turn, row.num * 4);
        velocity.set(record.velocity, row.num * 3);
        spin.set(record.spin, row.num * 3);
      } else throw new Error(record.op);
    }
    for (const sink of this.sinks) sink({ remote: true, spawned: [], destroyed: [], moved: [], changed: [], events: [] });
  }

  join(info) {
    const id = `player/${info.clientId}`;
    this.end(id);
    const data = info.data ? { ...info.data } : { feetPosition: info.at?.feet ?? [0, 0, 0], displayName: info.displayName };
    const row = this.add(id, 'player', { ...data, state: info.state ?? {} }, 'main');
    row.arrival = info.arrival;
    if (info.isLocal) this.batch.spawned.push(row);
    return row;
  }

  leave(clientId) { this.end(`player/${clientId}`); }
  hear(event) { this.heard.push(event); }
  reassigned() { this.reassigns += 1; }
  players() { return [...this.byId.values()].filter((row) => row.kind === 'player').map((row) => row.id).sort(); }
}

const storage = () => {
  const kept = new Map();
  return { kept, getItem: (key) => kept.get(key) ?? null, setItem: (key, value) => kept.set(key, String(value)), removeItem: (key) => kept.delete(key) };
};

export const FILES = {
  crate: { feetPosition: [5, 0, 0], state: { hp: 100 } },
  ball: { feetPosition: [10, 0, 0], state: {} },
  lamp: { feetPosition: [0, 3, 0], state: { on: false } },
};

export async function open(table, name, { room = null, files = FILES, shelf = storage(), disk = null, tick = () => {}, state = null, build = 'b1', config = {}, wait = true } = {}) {
  const world = new WorldDouble(files);
  const page = { name, table, world, dead: false, went: null, shelf, wire: null, tick, ready: false };
  page.browser = table.browserOf(page, { room, shelf, ahead: table.pages.length * 1234.5, database: disk });
  page.kept = state;
  const kit = { game: { id: 'test', build, config }, site: {}, world, page: { me: { name, guest: true }, kept: { read: async () => ({ state: page.kept }) }, toast() {} } };
  page.rooms = world.rooms = createRooms(kit, { browser: page.browser, sleep: (ms) => new Promise((resolve) => { table.at(table.time + ms, resolve); }) });
  page.id = () => `player/${page.rooms.clientId}`;
  page.step = () => {
    if (!page.ready) return;
    page.rooms.frame(table.time);
    page.tick(page);
    world.step();
    page.rooms.sent(table.time);
  };
  table.pages.push(page);
  page.rooms.ready().then(() => { page.ready = true; }, (error) => { page.failed = error; });
  if (wait) await table.until(() => page.ready || page.failed, 20000);
  if (page.failed) throw page.failed;
  if (wait) await table.run(100);
  return page;
}

export const roomNamed = (page) => new URL(page.rooms.invite().url).searchParams.get('room');
export const lookOf = ({ world }) => {
  const rows = [...world.byId].filter(([, row]) => row.audience !== 'local').map(([key, row]) => [key, row.data.state, world.feetOf(key).map((v) => Math.round(v * 100) / 100)]);
  return JSON.stringify(rows.sort(([a], [b]) => (a < b ? -1 : 1)), (key, value) => (value && typeof value === 'object' && !Array.isArray(value) ? Object.fromEntries(Object.entries(value).sort()) : value));
};
export { roomOf };
