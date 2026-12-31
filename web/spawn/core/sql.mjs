import { Refusal } from './refusal.mjs';
import { again } from '../device/again.mjs';

const APPLIED = 'CREATE TABLE IF NOT EXISTS spawn_applied (n INTEGER PRIMARY KEY, statement TEXT NOT NULL)';
const ONCE = 'CREATE TABLE IF NOT EXISTS spawn_once (who TEXT, file TEXT, id TEXT, reply TEXT NOT NULL, PRIMARY KEY (who, file, id))';
const SAVE_AFTER_MS = 1000;

function skip(text, at) {
  const code = text[at];
  if (code === '-' && text[at + 1] === '-') {
    const end = text.indexOf('\n', at);
    return end < 0 ? text.length : end;
  }
  if (code === '/' && text[at + 1] === '*') {
    const end = text.indexOf('*/', at + 2);
    return end < 0 ? text.length : end + 2;
  }
  const close = code === '[' ? ']' : code === "'" || code === '"' || code === '`' ? code : null;
  if (close === null) return at;
  const end = text.indexOf(close, at + 1);
  return end < 0 ? text.length : end + 1;
}

export function statementsOf(text) {
  const out = [];
  let from = 0;
  let words = '';
  for (let at = 0; at < text.length;) {
    const next = skip(text, at);
    if (next !== at) {
      if (text[at] !== '-' && text[at] !== '/') words += ' ? ';
      else words += ' ';
      at = next;
      continue;
    }
    if (text[at] === ';' && (!/^\s*create\s+(temp\s+|temporary\s+)?trigger\b/i.test(words) || /\bend\s*$/i.test(words))) {
      if (words.trim() !== '') out.push(text.slice(from, at).trim());
      from = at + 1;
      words = '';
    } else words += text[at];
    at += 1;
  }
  if (words.trim() !== '') out.push(text.slice(from).trim());
  return out;
}

export async function pageKit() {
  const at = new URL('../../vendor/sqlite/sql.wasm', import.meta.url);
  const wasm = async () => {
    const answer = await fetch(at);
    if (!answer.ok) throw new TypeError(`Failed to fetch ${at}: ${answer.status}`);
    return answer.arrayBuffer();
  };
  const [{ default: make }, wasmBinary] = await Promise.all([again(() => import('../../vendor/sqlite/sql.mjs')), again(wasm)]);
  return make({ wasmBinary });
}

const settled = (request) => new Promise((done, fail) => {
  request.onsuccess = () => done(request.result);
  request.onerror = () => fail(request.error);
});

export function pageShelf(id) {
  if (!globalThis.indexedDB) return { read: async () => null, write: async () => {} };
  const request = globalThis.indexedDB.open('spawn-tables', 1);
  request.onupgradeneeded = () => request.result.createObjectStore('tables');
  const opened = settled(request);
  return {
    read: async () => (await settled((await opened).transaction('tables').objectStore('tables').get(id))) ?? null,
    write: async (bytes) => { await settled((await opened).transaction('tables', 'readwrite').objectStore('tables').put(bytes, id)); },
  };
}

export class Tables {
  constructor({ text = null, shelf, kit = pageKit, fault = () => {} }) {
    Object.assign(this, { text, shelf, kit, fault, opening: null, db: null, due: null });
  }

  open() {
    this.opening ??= (async () => {
      const [{ Database }, bytes] = await Promise.all([this.kit(), this.shelf.read()]);
      const db = new Database(bytes);
      db.run('PRAGMA foreign_keys = ON');
      db.run(APPLIED);
      db.run(ONCE);
      const done = db.exec('SELECT count(*) FROM spawn_applied')[0].values[0][0];
      statementsOf(this.text ?? '').forEach((statement, n) => {
        if (n < done) return;
        try {
          db.run(statement);
        } catch (error) {
          throw new Error(`database.sql: statement ${n + 1}: ${error.message}`, { cause: error });
        }
        db.run('INSERT INTO spawn_applied VALUES (?, ?)', [n, statement]);
      });
      this.db = db;
      this.keep();
    })();
    return this.opening;
  }

  async run(list, once = null) {
    await this.open();
    const { db } = this;
    let rows = [];
    let changes = 0;
    db.run('BEGIN');
    try {
      const first = once && db.exec('SELECT reply FROM spawn_once WHERE who = ? AND file = ? AND id = ?', once)[0];
      if (first) {
        db.run('COMMIT');
        return JSON.parse(first.values[0][0]);
      }
      for (const { text, values } of list) {
        const statement = db.prepare(text);
        try {
          statement.bind(values);
          const its = [];
          while (statement.step()) its.push(statement.getAsObject());
          if (its.length !== 0 || statement.getColumnNames().length !== 0) rows = its;
        } finally {
          statement.free();
        }
        if (/^\s*(insert|update|delete|replace|with)\b/i.test(text)) changes += db.getRowsModified();
      }
      if (once) db.run('INSERT INTO spawn_once VALUES (?, ?, ?, ?)', [...once, JSON.stringify({ rows, changes })]);
      db.run('COMMIT');
    } catch (error) {
      try {
        db.run('ROLLBACK');
      } catch {
        this.fault(error, 'sql');
      }
      if (!/constraint/i.test(error.message)) this.fault(error, 'sql');
      throw new Refusal('refused', error.message);
    }
    this.keep();
    return { rows, changes };
  }

  keep() {
    this.due ??= setTimeout(() => { this.flush().catch((error) => this.fault(error, 'sql')); }, SAVE_AFTER_MS);
  }

  async flush() {
    if (this.due === null || this.db === null) return;
    clearTimeout(this.due);
    this.due = null;
    const bytes = this.db.export();
    this.db.run('PRAGMA foreign_keys = ON');
    await this.shelf.write(bytes);
  }
}
