import { roomOf, Table } from '../../../spawn/net/test/table.mjs';
import { World } from '../../world/world.mjs';
import { createRooms } from '../index.mjs';

export { Table };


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

const quiet = { warn: console.warn };
console.warn = (...said) => (/needs Spawn|is a service/.test(said[0]) ? undefined : quiet.warn(...said));

export class Stage {
  constructor(files, { scripts = {}, config = {}, places = {}, sims } = {}) {
    const rows = Object.entries(files).map(([id, spec]) => ({ id, ...structuredClone(spec) }));
    const site = { id: 'test', config, sims, scripts: Object.fromEntries(Object.entries(scripts).map(([path, module]) => [path, async () => module])), order: Object.keys(scripts), places: { main: { config: { state: {}, worldBounds: { bottom: false } }, rows }, ...places } };
    this.ports = {};
    this.world = new World(site, this.ports);
    this.faults = [];
    this.world.onFault((fault) => this.faults.push(`${fault.script}:${fault.hook}: ${fault.message}`));
    this.heard = [];
    this.reassigns = 0;
    const { hear, reassigned } = this.world;
    this.world.hear = (event) => {
      this.heard.push(event);
      hear.call(this.world, event);
    };
    this.world.reassigned = (row) => {
      this.reassigns += 1;
      reassigned.call(this.world, row);
    };
  }

  get byId() { return this.world.byId; }
  row(id) { return this.world.row(id); }
  feetOf(id) {
    const { num } = this.row(id);
    return [...this.world.columns.feet.subarray(num * 3, num * 3 + 3)];
  }

  get(id, path) { return path.split('.').reduce((at, part) => at?.[part], this.row(id)?.data); }
  spawn(spec) { return this.world.spawn(spec).id; }
  destroy(id) { this.world.destroy(id); }
  write(id, path, value) {
    if (path === 'parent') this.world.putParent(this.row(id), value);
    else this.world.setPath(this.row(id), path, structuredClone(value));
  }

  move(id, [x, y, z], [vx, vy, vz] = [0, 0, 0]) {
    const row = this.row(id);
    this.world.putFeet(row, { x, y, z });
    this.world.askVelocity(row, { x: vx, y: vy, z: vz });
  }

  step() { this.world.step(); }
  players() { return this.world.playerRows(null).map((row) => row.id).sort(); }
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

export async function open(table, name, { room = null, files = FILES, shelf = storage(), disk = null, tick = () => {}, state = null, build = 'b1', config = {}, wait = true, ...more } = {}) {
  const world = new Stage(files, { config, ...more });
  const page = { name, table, world, dead: false, went: null, shelf, wire: null, tick, ready: false };
  page.browser = table.browserOf(page, { room, shelf, ahead: table.pages.length * 1234.5, database: disk });
  page.kept = state;
  const kit = { game: { id: 'test', build, config }, site: {}, world: world.world, page: { me: { name, guest: true }, kept: { read: async () => ({ state: page.kept }) }, toast() {} } };
  page.rooms = world.ports.rooms = createRooms(kit, { browser: page.browser, sleep: (ms) => new Promise((resolve) => { table.at(table.time + ms, resolve); }) });
  page.id = () => `player/${page.rooms.clientId}`;
  let ticksAt = null;
  page.step = () => {
    if (!page.ready) return;
    page.rooms.frame(table.time);
    page.tick(page);
    ticksAt ??= table.time;
    for (; ticksAt <= table.time; ticksAt += world.world.tickSeconds * 1000) world.step();
    page.rooms.sent(table.time);
  };
  table.pages.push(page);
  world.world.load().then(() => page.rooms.ready()).then(() => {
    world.world.begin();
    page.ready = true;
  }, (error) => { page.failed = error; });
  if (wait) await table.until(() => page.ready || page.failed, 20000);
  if (page.failed) throw page.failed;
  if (wait) await table.run(100);
  return page;
}

export const roomNamed = (page) => new URL(page.rooms.invite().url).searchParams.get('room');
export const lookOf = ({ world }) => {
  const rows = [...world.byId, ...['@world', '@place/main'].map((key) => [key, world.row(key)])].filter(([, row]) => row.audience !== 'local' && row.kind !== 'camera').map(([key, row]) => [key, row.data.state, row.parent?.id, world.feetOf(key).map((v) => Math.round(v * 100) / 100)]);
  return JSON.stringify(rows.sort(([a], [b]) => (a < b ? -1 : 1)), (key, value) => (value && typeof value === 'object' && !Array.isArray(value) ? Object.fromEntries(Object.entries(value).sort()) : value));
};
export { roomOf };
