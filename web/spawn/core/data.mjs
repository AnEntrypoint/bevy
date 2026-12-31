import { Refusal } from './refusal.mjs';

const LOG_KEPT = 100;
const RECEIPTS_KEPT = 256;
const PAGE_ROWS = 500;
const STREAM_BYTES = 4 * 1024 * 1024;
const FOLDS = { add: (was, by) => was + by, max: Math.max, or: (was, by) => Number(BigInt(was) | BigInt(by)) };

const settled = (request) => new Promise((done, fail) => {
  request.onsuccess = () => done(request.result);
  request.onerror = () => fail(request.error);
});

export function pageShelf(id) {
  if (!globalThis.indexedDB) return { read: async () => null, write: async () => {} };
  const request = globalThis.indexedDB.open(`spawn-data:${id}`, 1);
  request.onupgradeneeded = () => request.result.createObjectStore('streams');
  const opened = settled(request);
  return {
    read: async (key) => (await settled((await opened).transaction('streams').objectStore('streams').get(key))) ?? null,
    write: async (key, value) => { await settled((await opened).transaction('streams', 'readwrite').objectStore('streams').put(value, key)); },
  };
}

function listOf(text, what) {
  let list;
  try {
    list = JSON.parse(text);
  } catch {
    throw new Refusal('refused', `${what} is no JSON list`);
  }
  if (!Array.isArray(list)) throw new Refusal('refused', `${what} is no JSON list`);
  return list;
}

export function phaseOf(key) {
  let hash = 2166136261;
  for (let at = 0; at < key.length; at += 1) hash = Math.imul(hash ^ key.charCodeAt(at), 16777619);
  return hash >>> 0;
}

const wantedOf = ({ keys, prefix }) => {
  if (keys) {
    const names = new Set(listOf(keys, 'keys').map(String));
    return (name) => names.has(name);
  }
  return prefix ? (name) => name.startsWith(prefix) : () => true;
};

export class Streams {
  constructor({ shelf }) {
    this.shelf = shelf;
    this.open = new Map();
  }

  stream(key) {
    let stream = this.open.get(key);
    if (!stream) {
      stream = this.shelf.read(key).then((kept) => ({ waits: new Set(), saving: Promise.resolve(), ...(kept ?? { revision: 0, values: [], log: [], receipts: [] }) })).then((its) => ({ ...its, values: new Map(its.values), receipts: new Map(its.receipts) }));
      this.open.set(key, stream);
    }
    return stream;
  }

  keep(key, stream) {
    const record = { revision: stream.revision, values: [...stream.values], log: [...stream.log], receipts: [...stream.receipts] };
    stream.saving = stream.saving.then(() => this.shelf.write(key, record));
    return stream.saving;
  }

  async save(key, { patch = '[]', actionId = '', expect = '' }) {
    const stream = await this.stream(key);
    const first = actionId ? stream.receipts.get(actionId) : undefined;
    if (first) return first;
    const reply = this.apply(stream, listOf(patch || '[]', 'patch'), expect);
    if (actionId) {
      stream.receipts.set(actionId, reply);
      for (const old of stream.receipts.keys()) {
        if (stream.receipts.size <= RECEIPTS_KEPT) break;
        stream.receipts.delete(old);
      }
    }
    if (reply.changed > 0 || actionId) await this.keep(key, stream);
    if (reply.changed > 0) for (const wake of [...stream.waits]) wake();
    return reply;
  }

  apply(stream, patch, expect) {
    if (expect !== '' && expect !== String(stream.revision)) return { changed: 0, conflict: true, revision: String(stream.revision) };
    const next = new Map(stream.values);
    const changed = new Map();
    for (const item of patch) {
      if (!Array.isArray(item) || typeof item[0] !== 'string') throw new Refusal('refused', 'a patch is a list of [name, value] pairs');
      const [name, value, fold] = item;
      const was = next.get(name);
      let is = value ?? null;
      if (fold !== undefined) {
        if (!Object.hasOwn(FOLDS, fold) || !Number.isInteger(value) || !Number.isInteger(was ?? 0)) throw new Refusal('refused', `${name}: add, max and or change whole numbers`);
        is = was === undefined ? value : FOLDS[fold](was, value);
      }
      if (is === null ? was === undefined : JSON.stringify(was) === JSON.stringify(is)) continue;
      if (is === null) next.delete(name);
      else next.set(name, is);
      changed.set(name, is);
    }
    if (changed.size === 0) return { changed: 0, conflict: false, revision: String(stream.revision) };
    if (JSON.stringify([...next]).length > STREAM_BYTES) throw new Refusal('fits', 'what is kept here holds 4 MB at most');
    stream.values = next;
    stream.revision += 1;
    stream.log.push({ revision: stream.revision, rows: [...changed] });
    if (stream.log.length > LOG_KEPT) stream.log.shift();
    return { changed: changed.size, conflict: false, revision: String(stream.revision) };
  }

  async get(key, asked) {
    const stream = await this.stream(key);
    const wanted = wantedOf(asked);
    const names = [...stream.values.keys()].filter((name) => wanted(name) && (!asked.after || name > asked.after)).sort();
    const page = names.slice(0, PAGE_ROWS);
    return { rows: JSON.stringify(page.map((name) => [name, stream.values.get(name)])), next: names.length > page.length ? page.at(-1) : '', revision: String(stream.revision) };
  }

  async watch(key, asked, waits) {
    const stream = await this.stream(key);
    const since = Number(asked.since) || 0;
    const wanted = wantedOf(asked);
    for (;;) {
      const revision = String(stream.revision);
      const oldest = stream.log[0]?.revision ?? stream.revision + 1;
      if (since > stream.revision || since < oldest - 1) return { events: '[]', revision, reset: true };
      const events = stream.log.filter((event) => event.revision > since).map((event) => ({ revision: String(event.revision), rows: event.rows.filter(([name]) => wanted(name)) })).filter((event) => event.rows.length > 0);
      if (events.length > 0 || !waits) return { events: JSON.stringify(events), revision, reset: false };
      await new Promise((done) => {
        const wake = () => {
          stream.waits.delete(wake);
          done();
        };
        stream.waits.add(wake);
      });
    }
  }
}
