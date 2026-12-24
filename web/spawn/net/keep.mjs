import { Reader, Writer } from './bytes.mjs';
import { DiskNames } from './names.mjs';
import { FROM_BLOCK, FROM_FILE, FROM_LINE } from './replica.mjs';
import { F32, PLAYER, TEXT, THING } from './schema.mjs';

const FORMAT = 1;
const ME_EVERY_MS = 3000;
const ROOM_EVERY_MS = 15000;
const ROWS_A_TICK = 400;
const OPEN_WAIT_MS = 1500;
const ROOMS_KEPT = 12;

const promised = (request) => new Promise((resolve, reject) => {
  request.onsuccess = () => resolve(request.result);
  request.onerror = () => reject(request.error);
});

export class Shelf {
  constructor(game, { local, database }) {
    this.prefix = `spawn:${game}:`;
    this.local = local;
    this.database = database;
    this.name = `spawn:${game}`;
    this.db = null;
    this.trouble = null;
  }

  read(key) {
    try {
      return JSON.parse(this.local?.getItem(this.prefix + key) ?? 'null');
    } catch {
      return null;
    }
  }

  write(key, value) {
    try {
      this.local?.setItem(this.prefix + key, typeof value === 'string' ? value : JSON.stringify(value));
      return true;
    } catch (error) {
      this.trouble = String(error);
      return false;
    }
  }

  async open() {
    if (this.db || !this.database) return this.db;
    const request = this.database.open(this.name, 1);
    request.onupgradeneeded = () => request.result.createObjectStore('rooms');
    this.db = await promised(request);
    return this.db;
  }

  async readRoom(room) {
    const load = this.open().then((db) => (db ? promised(db.transaction('rooms').objectStore('rooms').get(room)) : null));
    const late = new Promise((resolve) => { setTimeout(() => resolve(null), OPEN_WAIT_MS); });
    try {
      return (await Promise.race([load, late])) ?? null;
    } catch (error) {
      this.trouble = String(error);
      return null;
    }
  }

  async fetch(keys) {
    const local = () => keys.map((key) => this.read(key));
    try {
      const db = await this.open();
      if (!db) return local();
      const store = db.transaction('rooms').objectStore('rooms');
      const kept = await Promise.all(keys.map((key) => promised(store.get(key))));
      return kept.map((value) => value ?? null);
    } catch (error) {
      this.trouble = String(error);
      return local();
    }
  }

  store(key, value) {
    if (!this.db) {
      this.write(key, value);
      return;
    }
    try {
      this.db.transaction('rooms', 'readwrite').objectStore('rooms').put(value, key);
    } catch (error) {
      this.trouble = String(error);
    }
  }

  writeRoom(room, value) {
    if (!this.db) return;
    try {
      const store = this.db.transaction('rooms', 'readwrite').objectStore('rooms');
      store.put(value, room);
      const known = (this.read('rooms') ?? []).filter((name) => name !== room);
      known.push(room);
      for (const old of known.splice(0, Math.max(0, known.length - ROOMS_KEPT))) store.delete(old);
      this.write('rooms', known);
    } catch (error) {
      this.trouble = String(error);
    }
  }
}

export class Keeper {
  constructor(replica, shelf, { slot, build, room }) {
    Object.assign(this, { replica, shelf, slot, build, room });
    this.turn = 0;
    this.bringing = 0;
    this.ownAt = -Infinity;
    this.savedAt = -Infinity;
    this.roomAt = 0;
    this.roomChanges = 0;
    this.walk = null;
  }

  keyOf(row) {
    return this.replica.memory.keyOf(row);
  }

  mine() {
    const { replica } = this;
    const rows = [];
    for (let row = 0; row < replica.size; row += 1) if (replica.alive[row] && replica.isKept(row) && replica.keepOf(row) === 'player') rows.push(row);
    const places = new Map(rows.map((row, at) => [row, at]));
    const things = rows.map((row) => {
      const has = {};
      for (const prop of replica.props) if (prop.has?.[row]) has[prop.name] = this.values(prop, row, places);
      return { block: replica.origin[row] === FROM_BLOCK ? this.keyOf(row) : null, has };
    });
    return { format: FORMAT, things };
  }

  values(prop, row, places) {
    const { replica } = this;
    const base = row * prop.scalars;
    const give = (kind, value) => {
      if (kind === THING) {
        const its = replica.rowOfRef(value);
        if (its < 0) return null;
        if (places.has(its)) return { kept: places.get(its) };
        if (replica.origin[its] === FROM_BLOCK && replica.ida[its] === replica.number) return { block: this.keyOf(its) };
        return replica.origin[its] === FROM_FILE ? { file: this.keyOf(its) } : null;
      }
      if (kind === PLAYER) return value === replica.number ? 'me' : value;
      if (kind === F32) return Number(value.toPrecision(9));
      return Number.isFinite(value) || typeof value === 'string' ? value : String(value);
    };
    const out = {};
    for (const col of prop.cols) {
      const key = col.part ? `${col.field}.${col.part}` : col.field;
      if (col.list) out[key] = (prop.lists.get(base + col.first) ?? []).map((value) => give(col.kind, value));
      else if (col.kind === TEXT) out[key] = Array.from({ length: col.n }, (_, i) => prop.texts.get(base + col.first + i) ?? '');
      else out[key] = Array.from({ length: col.n }, (_, i) => give(col.kind, prop.shadow[base + col.first + i]));
    }
    return out;
  }

  restore() {
    this.replica.scan();
    this.restoreMine();
    return this.bring(this.ownRows());
  }

  ownRows() {
    const { replica } = this;
    const rows = [];
    for (let row = 0; row < replica.size; row += 1) if (replica.alive[row] && replica.origin[row] === FROM_BLOCK && replica.ida[row] === replica.number && replica.keepOf(row) !== 'player') rows.push(row);
    return rows;
  }

  placeOf(row) {
    const keep = this.replica.keepOf(row);
    return `own:${this.slot}:${keep}:${keep === 'room' ? this.room : this.turn}:${this.keyOf(row)}`;
  }

  bring(rows) {
    if (rows.length === 0) return null;
    const places = rows.map((row) => this.placeOf(row));
    this.bringing += 1;
    return this.shelf.fetch(places).then((kept) => {
      const { replica } = this;
      const { blocks, files } = this.named();
      rows.forEach((row, at) => {
        const has = kept[at]?.format === FORMAT ? kept[at].has : null;
        if (has === null || !replica.alive[row]) return;
        for (const prop of replica.props) if (has[prop.name]) this.put(prop, row, has[prop.name], [], files, blocks);
      });
      replica.scan();
      for (const row of rows) replica.ownMoved.delete(row);
    }).finally(() => { this.bringing -= 1; });
  }

  async toSlot(turn) {
    if (turn === this.turn) return;
    const rows = this.ownRows().filter((row) => this.replica.keepOf(row) === 'slot');
    this.saveOwn();
    this.turn = turn;
    for (const row of rows) this.replica.memory.refill(row);
    this.replica.scan();
    await this.bring(rows);
  }

  saveOwn() {
    const { replica } = this;
    if (this.bringing > 0) return;
    for (const row of replica.ownMoved) {
      if (!replica.alive[row]) continue;
      const has = {};
      for (const prop of replica.props) if (prop.has?.[row]) has[prop.name] = this.values(prop, row, new Map());
      this.shelf.store(this.placeOf(row), { format: FORMAT, has });
    }
    replica.ownMoved.clear();
  }

  named() {
    const { replica } = this;
    const blocks = new Map();
    const files = new Map();
    for (let row = 0; row < replica.size; row += 1) {
      if (!replica.alive[row]) continue;
      if (replica.origin[row] === FROM_BLOCK && replica.ida[row] === replica.number) blocks.set(this.keyOf(row), row);
      if (replica.origin[row] === FROM_FILE) files.set(this.keyOf(row), row);
    }
    return { blocks, files };
  }

  restoreMine() {
    const kept = this.shelf.read(`${this.slot}:me`);
    if (kept?.format !== FORMAT) return;
    const { replica } = this;
    const { blocks, files } = this.named();
    const rows = kept.things.map(({ block }) => {
      if (block !== null) return blocks.get(block) ?? -1;
      const row = replica.memory.makeThing();
      if (!replica.alive[row]) replica.made(row);
      return row;
    });
    kept.things.forEach(({ has }, at) => {
      if (rows[at] < 0) return;
      for (const prop of replica.props) if (has[prop.name]) this.put(prop, rows[at], has[prop.name], rows, files, blocks);
    });
    replica.scan();
  }

  put(prop, row, values, rows, files, blocks) {
    const { replica } = this;
    const { memory } = replica;
    if (!prop.has?.[row]) memory.attach(prop.id, row);
    const take = (kind, value) => {
      if (kind === THING) {
        const its = value === null ? undefined : value.kept !== undefined ? rows[value.kept] : value.block !== undefined ? blocks.get(value.block) : files.get(value.file);
        return its === undefined || its < 0 ? 0 : memory.refOf(its);
      }
      if (kind === PLAYER) return value === 'me' ? replica.number : Number(value) || 0;
      return kind === TEXT ? String(value) : Number(value);
    };
    for (const col of prop.cols) {
      const its = values[col.part ? `${col.field}.${col.part}` : col.field];
      if (!Array.isArray(its)) continue;
      if (col.list) memory.storeList(prop.source, row, col.first, its.map((value) => take(col.kind, value)));
      else if (its.length === col.n) memory.store(prop.source, row, col.first, col.n, its.map((value) => take(col.kind, value)));
    }
    memory.wrote(prop.id, row);
    const had = Boolean(prop.has?.[row]);
    if (had) replica.compare(prop, row);
    else replica.gained(prop, row);
  }

  tick(now, room) {
    if (this.replica.ownMoved.size > 0 && now - this.ownAt >= ME_EVERY_MS) {
      this.ownAt = now;
      this.saveOwn();
    }
    if (this.replica.keptChanged && now - this.savedAt >= ME_EVERY_MS) this.saveMine(now);
    if (room === null) {
      this.walk = null;
      return;
    }
    if (!this.walk && now - this.roomAt >= ROOM_EVERY_MS && this.roomChanges !== this.replica.changes) this.begin();
    if (this.walk) this.step(now, room, ROWS_A_TICK);
  }

  saveMine(now) {
    this.replica.keptChanged = false;
    this.savedAt = now;
    this.shelf.write(`${this.slot}:me`, this.mine());
  }

  begin() {
    this.roomChanges = this.replica.changes;
    this.walk = { row: 0, count: 0, names: new DiskNames(this.replica), body: new Writer(65536) };
  }

  step(now, room, most) {
    const { replica, walk } = this;
    const until = Math.min(replica.size, walk.row + most);
    for (; walk.row < until; walk.row += 1) {
      const { row } = walk;
      if (!replica.alive[row] || replica.secret[row] || replica.owned(row) || replica.isKept(row)) continue;
      const record = replica.touchedRecord(row, walk.names);
      if (record === null) continue;
      walk.body.blob(record);
      walk.count += 1;
    }
    if (walk.row < replica.size) return;
    this.walk = null;
    this.roomAt = now;
    this.shelf.writeRoom(room.name, {
      ...room, format: FORMAT, build: this.build, shape: replica.fingerprint, now: replica.memory.now(),
      gone: [...replica.fileGone], names: walk.names.nameList, count: walk.count, bytes: walk.body.done(),
    });
  }

  saveAll(now, room) {
    this.saveMine(now);
    this.saveOwn();
    if (room === null) return;
    this.begin();
    this.step(now, room, Infinity);
  }

  restoreRoom(saved) {
    const { replica } = this;
    if (saved?.format !== FORMAT || saved.build !== this.build || saved.shape !== replica.fingerprint) return false;
    replica.scan();
    for (const n of saved.gone) {
      const row = replica.rowOf(0, n);
      replica.fileGone.add(n);
      if (row < 0) continue;
      replica.unregister(row);
      replica.memory.end(row);
    }
    const names = new DiskNames(replica, saved.names);
    const r = new Reader(saved.bytes);
    for (let left = saved.count; left > 0; left -= 1) {
      const record = replica.readRecord(names, new Reader(r.blob()));
      if (record.origin === FROM_LINE || record.origin === 0) replica.applyRecord(null, record, replica.tick, saved.now);
    }
    const passed = saved.now - replica.memory.now();
    if (passed > 0) replica.memory.shiftClock(passed);
    return true;
  }
}
