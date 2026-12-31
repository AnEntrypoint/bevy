import { seat, share } from '../../core/pages.mjs';
import { createNet } from '../index.mjs';
import { adapt } from './words.mjs';

const MARK = 0x20000;
const STEP_MS = 1000 / 60;
const BACKLOG = 32768;

const sizeOf = (field) => {
  const [, base, , many] = /^([a-z]+\d*f?)(\[(\d*)\])?$/.exec(field.type);
  const each = { position: 8, time: 3, vec2f: 2, vec3f: 3, vec4f: 4, quat: 4 }[base] ?? 1;
  return field.type.endsWith('[]') ? 1 : each * (many ? Number(many) : 1);
};

export class MemoryDouble {
  constructor(schema) {
    this.props = schema.map((prop, at) => {
      let offset = 0;
      const fields = prop.fields.map(([name, type, more = {}]) => {
        const field = { name, type, offset, ...more };
        offset += sizeOf(field);
        return field;
      });
      return { id: at + 10, name: prop.name, local: prop.local ?? false, server: prop.server === true, secret: prop.secret === true, fields, words: offset };
    });
    const buffer = new ArrayBuffer(16 * 1024 * 1024);
    this.views = { f: new Float32Array(buffer), i: new Int32Array(buffer), u: new Uint32Array(buffer) };
    this.next = 1;
    this.places = new Map(this.props.map((prop) => [prop.id, []]));
    this.texts = new Map();
    this.lists = new Map();
    this.alive = [];
    this.gens = [];
    this.free = [];
    this.keys = [];
    this.events = [];
    this.seconds = 0;
    this.net = null;
    this.laid = () => {};
    this.changed = [];
  }

  prop(name) { return this.props.find((prop) => prop.name === name); }
  rows() { return this.alive.length; }
  now() { return this.seconds; }
  shiftClock(by) { this.seconds += by; }
  address(id, row) { return this.places.get(id)[row] ?? 0; }
  handleOf(row) { return row + this.gens[row] * MARK; }
  rowOfHandle(word) {
    const row = word % MARK;
    return word !== 0 && this.alive[row] && this.handleOf(row) === word ? row : -1;
  }
  rowOfThing(thing) { return thing?.row ?? -2; }
  keyOf(row) { return this.keys[row]; }
  timeOf(word) { return this.views.f[word]; }
  setTime(word, value) { this.views.f[word] = value; }
  textOf(word) { return this.texts.get(word) ?? ''; }
  setText(word, value) { this.texts.set(word, value); }
  listOf(word) { return this.lists.get(word) ?? []; }
  setList(word, field, items) { this.lists.set(word, [...items]); }

  drain(visit) {
    const { events } = this;
    this.events = [];
    for (const [kind, id, row] of events) visit(kind, id, row);
  }

  makeThing(key = null) {
    const row = this.free.pop() ?? Math.max(1, this.alive.length);
    this.alive[row] = true;
    this.gens[row] = (this.gens[row] ?? 0) + 1;
    this.keys[row] = key;
    this.net?.grow(row + 1);
    return row;
  }

  attach(id, row) {
    const prop = this.props.find((other) => other.id === id);
    this.places.get(id)[row] = this.next;
    this.next += Math.max(1, prop.words);
  }

  detach(id, row) { this.places.get(id)[row] = 0; }
  wrote(id, row) { this.changed.push([id, row]); }

  end(row) {
    this.alive[row] = false;
    for (const list of this.places.values()) list[row] = 0;
    this.free.push(row);
  }

  lay(blocks) {
    this.blocks = blocks;
    blocks.forEach(({ key, per, has }, n) => {
      const row = this.makeThing(key);
      this.net.made(row, per ? { per: n } : { file: n });
      this.fill(row, has);
    });
  }

  fill(row, has) {
    for (const [name, values] of Object.entries(has)) {
      const prop = this.prop(name);
      this.attach(prop.id, row);
      this.events.push([1, prop.id, row]);
      for (const [field, value] of Object.entries(values)) this.set(row, name, field, value);
    }
  }

  refill(row) {
    const block = this.blocks.find(({ key }) => key === this.keys[row]);
    for (const [name, values] of Object.entries(block.has)) for (const [field, value] of Object.entries(values)) this.set(row, name, field, value);
  }

  restart(keeps) {
    for (let row = 1; row < this.alive.length; row += 1) if (this.alive[row] && !keeps(row)) this.end(row);
    this.blocks.forEach(({ key, per, has }, n) => {
      if (per) return;
      const row = this.makeThing(key);
      this.net.made(row, { file: n });
      this.fill(row, has);
    });
  }

  spawn(has) {
    const row = this.makeThing();
    this.events.push([3, 0, row]);
    this.fill(row, has);
    return row;
  }

  scale() { return 1; }

  destroy(row) {
    this.events.push([4, 0, row]);
    this.end(row);
  }

  field(name, field) {
    const prop = this.prop(name);
    return [prop, prop.fields.find((other) => other.name === field)];
  }

  set(row, name, fieldName, value) {
    const [prop, field] = this.field(name, fieldName);
    const word = this.address(prop.id, row) + field.offset;
    if (word < 1) throw new Error(`${name} is not on ${row}`);
    if (field.type === 'text') this.texts.set(word, value);
    else if (field.type.endsWith('[]')) this.lists.set(word, [...value]);
    else if (field.type === 'position') {
      const [space, x, y, z, parent = 0] = value;
      this.views.i[word] = space;
      this.views.u[word + 1] = parent;
      [x, y, z].forEach((v, i) => {
        this.views.i[word + 2 + i] = Math.floor(v / 8);
        this.views.f[word + 5 + i] = v - Math.floor(v / 8) * 8;
      });
    } else {
      const view = /^(f32|vec|quat|time)/.test(field.type) ? this.views.f : /^i/.test(field.type) ? this.views.i : this.views.u;
      [value].flat().forEach((v, i) => { view[word + i] = v; });
    }
    if (!prop.local) this.events.push([0, prop.id, row]);
  }

  get(row, name, fieldName) {
    const [prop, field] = this.field(name, fieldName);
    const base = this.address(prop.id, row);
    if (base === 0) return undefined;
    const word = base + field.offset;
    if (field.type === 'text') return this.textOf(word);
    if (field.type.endsWith('[]')) return this.listOf(word);
    if (field.type === 'position') return [this.views.i[word], ...[2, 3, 4].map((i) => this.views.i[word + i] * 8 + this.views.f[word + i + 3])];
    const view = /^(f32|vec|quat|time)/.test(field.type) ? this.views.f : /^i/.test(field.type) ? this.views.i : this.views.u;
    const n = sizeOf(field);
    return n === 1 ? view[word] : Array.from(view.subarray(word, word + n));
  }

  scalarOf(name, fieldName) {
    let at = 0;
    for (const field of this.prop(name).fields) {
      if (field.name === fieldName) return at;
      if (!field.local) at += field.type === 'position' ? 5 : field.type === 'time' ? 1 : sizeOf(field);
    }
    return -1;
  }

  add(row, name, field, delta) {
    this.set(row, name, field, this.get(row, name, field) + delta);
    this.net.added(this.prop(name).id, row, this.scalarOf(name, field), delta);
  }

  law(row, name, field, delta) {
    this.set(row, name, field, this.get(row, name, field) + delta);
    this.events.pop();
    this.net.lawed(this.prop(name).id, row, this.scalarOf(name, field));
  }

  having(...names) {
    const lists = names.map((name) => this.places.get(this.prop(name).id));
    const rows = [];
    for (let row = 1; row < this.alive.length; row += 1) if (this.alive[row] && lists.every((list) => list[row])) rows.push(row);
    return rows;
  }
}

const random = (seed) => {
  let state = seed;
  return () => {
    state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
    return state / 4294967296;
  };
};

const storage = () => {
  const kept = new Map();
  return { kept, getItem: (key) => kept.get(key) ?? null, setItem: (key, value) => kept.set(key, String(value)), removeItem: (key) => kept.delete(key) };
};

class Wire {
  constructor(page, room) {
    Object.assign(this, { page, room, ids: new Map(), pages: new Map(), changes: [], inbox: [], open: true });
  }

  idOf(other) {
    if (!this.ids.has(other)) {
      this.ids.set(other, this.ids.size + 1);
      this.pages.set(this.ids.size, other);
    }
    return this.ids.get(other);
  }

  sendTo(peer, bytes) { return this.page.table.carry(this, this.pages.get(peer), bytes, true); }
  sendUnreliable(peer, bytes) { return this.page.table.carry(this, this.pages.get(peer), bytes, false); }
  takeChanges() { return this.changes.splice(0); }
  drain() { return this.inbox.splice(0); }
  leave() { this.page.table.leave(this, 100); }

  hostRanking() {
    const { table } = this.page;
    return [this, ...this.pages.values()].filter((wire) => table.costs.has(wire.page)).map((wire) => ({ peer: wire === this ? 0 : this.idOf(wire), unreachable: 0, worst: table.costs.get(wire.page) }));
  }
}

export class Table {
  constructor({ seed = 7, delay = 30, jitter = 5, loss = 0, rate = Infinity, meet = 500 } = {}) {
    Object.assign(this, { delay, jitter, loss, rate, meet, time: 0, queue: [], order: 0, wires: new Set(), pages: [], random: random(seed), roads: new Map(), costs: new Map(), cut: () => false });
  }

  at(time, work) {
    this.order += 1;
    this.queue.push({ time, order: this.order, work });
  }

  browserOf(page, { room = null, shelf, ahead, database = null }) {
    return {
      local: shelf, database, href: `https://game.test/play${room ? `?room=${room}` : ''}`,
      go: (href) => { page.went = href; page.dead = true; }, again: () => { page.went = 'again'; page.dead = true; },
      clock: () => this.time + ahead, claim: null,
      wire: async ({ room: its }) => {
        page.wire = new Wire(page, its);
        for (const other of this.wires) if (other.room === its) this.join(page.wire, other);
        this.wires.add(page.wire);
        return page.wire;
      },
    };
  }

  async open(name, { schema, blocks, room = null, tick = () => {}, shelf = storage(), ahead = this.pages.length * 1234.5, viewer = null, build = 'b1', database = null }) {
    const memory = new MemoryDouble(schema);
    const page = { name, memory, tick, table: this, dead: false, went: null, shelf, wire: null };
    page.browser = this.browserOf(page, { room, shelf, ahead, database });
    for (const before = Date.now(), end = performance.now() + 3; Date.now() === before && performance.now() < end;);
    page.net = await createNet(adapt(memory), { game: 'test', build, browser: page.browser, viewer: () => (viewer ? viewer(page) : null) });
    memory.net = page.net;
    page.net.grow(memory.rows());
    memory.lay(blocks);
    await page.net.restore();
    this.pages.push(page);
    return page;
  }

  join(one, two) {
    this.at(this.time + this.meet, () => {
      if (!this.wires.has(one) || !this.wires.has(two)) return;
      one.changes.push([one.idOf(two), true]);
      two.changes.push([two.idOf(one), true]);
    });
  }

  part(one, two) {
    one.changes.push([one.idOf(two), false]);
    two.changes.push([two.idOf(one), false]);
  }

  leave(wire, after) {
    if (!this.wires.has(wire)) return;
    this.at(this.time + this.delay + after, () => {
      this.wires.delete(wire);
      for (const other of this.wires) if (other.room === wire.room && other.ids.has(wire)) other.changes.push([other.idOf(wire), false]);
    });
  }

  kill(page) {
    page.dead = true;
    this.wires.delete(page.wire);
  }

  carry(from, to, bytes, sure) {
    if (!to || !this.wires.has(to)) return false;
    const key = `${from.page.name}>${to.page.name}`;
    const road = this.roads.get(key) ?? { free: 0, last: 0, bytes: 0 };
    this.roads.set(key, road);
    const begins = Math.max(this.time, road.free);
    if (!sure && this.rate !== Infinity && ((begins - this.time) * this.rate) / 1000 > BACKLOG) return false;
    road.free = begins + ((bytes.length + 50) * 1000) / this.rate;
    road.bytes += bytes.length + 50;
    if (this.cut(from.page, to.page)) return true;
    let arrives = road.free + this.delay + this.random() * this.jitter;
    if (this.random() < this.loss) {
      if (!sure) return true;
      arrives += this.delay * 3;
    }
    if (sure) arrives = road.last = Math.max(road.last, arrives);
    const copy = bytes.slice();
    this.at(arrives, () => { if (this.wires.has(to) && !to.page.dead) to.inbox.push([to.idOf(from), copy]); });
    return true;
  }

  async run(ms) {
    const until = this.time + ms;
    while (this.time < until) {
      this.time += STEP_MS;
      this.queue.sort((a, b) => a.time - b.time || a.order - b.order);
      while (this.queue.length > 0 && this.queue[0].time <= this.time) this.queue.shift().work();
      for (const page of this.pages) {
        if (page.dead) continue;
        if (page.step) {
          page.step();
          continue;
        }
        page.net.before();
        page.memory.seconds += STEP_MS / 1000;
        if (!page.net.waits()) page.tick(page);
        page.net.after();
      }
      await null;
      if (Math.floor(this.time / 500) !== Math.floor((this.time - STEP_MS) / 500)) await new Promise((resolve) => { setImmediate(resolve); });
    }
  }

  async until(done, ms) {
    const began = this.time;
    while (!done()) {
      if (this.time - began > ms) return Infinity;
      await this.run(50);
    }
    return this.time - began;
  }
}

export async function openReal(table, name, { game, tick = () => {}, room = null, shelf = storage(), database = null }) {
  const from = (path) => import(`${path}?page=${name}`);
  const [memory, world, start, authority, players, index, words] = await Promise.all(
    ['../../core/memory.mjs', '../../core/world.mjs', '../../core/start.mjs', '../authority.mjs', '../players.mjs', '../index.mjs', '../../core/run.mjs'].map(from),
  );
  const page = { name, memory, world, players, authority, run: words.run, adds: words.adds, table, dead: false, went: null, shelf, wire: null, faults: [] };
  const browser = table.browserOf(page, { room, shelf, ahead: table.pages.length * 1234.5, database });
  const create = async (its, more) => {
    page.net = await index.createNet(its, { game: 'test', build: 'b1', browser, emit: world.emit, ...more });
    return Object.assign(Object.create(page.net), { runs: authority.runs, get self() { return players.me; } });
  };
  seat(memory);
  await start.lay({ name: 'test', tools: [], parts: {}, types: {}, places: {}, media: {}, order: [], load: {}, ...game }, { net: { create }, device: { fault: (error) => page.faults.push(error), beat() {}, still() {}, settle() {} } });
  share();
  await start.fill();
  world.on('tick', () => tick(page));
  page.step = () => start.tick();
  table.pages.push(page);
  return page;
}

export const roomOf = (page) => new URL(page.net.invite()).searchParams.get('room');
