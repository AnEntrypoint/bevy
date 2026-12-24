import { Refusal } from "../../spawn/core/refusal.mjs";

const ASK = "~ask", ANSWER = "~answer", WAIT_MS = 30000, VALUES = 100, BACKUPS = 10, MARK = [..."SQLite format 3\0"].map((c) => c.charCodeAt(0)), READS = /^\s*(select|with|pragma|explain)\b/i, NOTHING = { rows: [], changes: 0, lastInsertRowid: 0 };
const refusal = (code, message) => Object.assign(new Error(message), { code, retriable: false });
const plainText = (text) => text.replace(/\\([`$\\'"])/g, "$1").replace(/\\n/g, "\n").replace(/\\t/g, "\t");

export class Desk {
  constructor(world) {
    this.world = world;
    this.asked = new Map();
    this.turn = Promise.resolve();
    this.opening = null;
    this.tables = null;
    this.its = null;
    this.sources = null;
    this.given = null;
    this.version = 0;
  }

  get isHost() { return this.world.ports.rooms?.isHost !== false; }

  tag() {
    const ask = (op, more) => this.ask({ op, ...more });
    return Object.assign((strings, ...values) => this.say(strings, values), { size: () => ask("size"), backup: (label) => ask("backup", { label: String(label) }), restore: (target) => ask("restore", { target }) });
  }

  say(strings, values) {
    const { world } = this, parts = [...strings], needs = parts.some((part) => /@caller\b/.test(part)), { running } = world;
    const bad = values.findIndex((v) => v !== null && !["string", "number", "boolean"].includes(typeof v));
    if (bad >= 0) return Promise.reject(refusal("bad_value", `ctx.sql binds a string, number, boolean or null; value ${bad + 1} is ${values[bad] === undefined ? "undefined" : "a structure"}`));
    if (values.length > VALUES) return Promise.reject(refusal("too_many_values", `ctx.sql binds at most ${VALUES} values`));
    if (needs && running !== null && running.row.kind !== "player" && running.row.kind !== "object" && world.playerRows(null).length > 1) return Promise.reject(refusal("statement_not_player_invocable", "ctx.sql: @caller has no player here"));
    if (world.quiet && !READS.test(parts[0])) return Promise.resolve({ ...NOTHING });
    return this.ask({ op: "sql", parts, values });
  }

  ask(what) {
    const { world } = this, me = world.localPlayer();
    if (this.isHost) return this.queue(what, me?.account?.userId ?? null);
    if (me === null) return Promise.reject(refusal("lost", "ctx.sql: no player is here to ask for"));
    return new Promise((done, fail) => {
      const n = world.newId(), bell = setTimeout(() => { this.asked.delete(n); fail(refusal("lost", "ctx.sql: the room's host did not answer")); }, WAIT_MS);
      this.asked.set(n, { done, fail, bell });
      world.ports.rooms.event({ id: n, name: ASK, payload: { ...what, n, by: me.id }, sourceId: me.id, place: me.place, to: world.root.id, tick: world.tick });
    });
  }

  hear(event) {
    const { world } = this, { payload } = event;
    if (event.name === ANSWER) {
      const one = this.asked.get(payload.n);
      if (one === undefined) return;
      this.asked.delete(payload.n);
      clearTimeout(one.bell);
      if (payload.error) one.fail(refusal(payload.error.code, payload.error.message)); else one.done(payload.result);
      return;
    }
    if (event.name !== ASK || !this.isHost) return;
    const by = world.row(payload.by), tell = (its) => world.ports.rooms?.event?.({ id: world.newId(), name: ANSWER, payload: { n: payload.n, ...its }, sourceId: world.root.id, audience: { player: payload.by }, tick: world.tick });
    const work = by?.kind !== "player" || event.from !== by.id ? Promise.reject(refusal("lost", "ctx.sql: the player who asks is not here")) : this.published(payload).then(() => this.queue(payload, by.account?.userId ?? null));
    work.then((result) => tell({ result }), (error) => tell({ error: { code: error.code ?? "refused", message: error.message } }));
  }

  async published({ op, parts, values }) {
    if (op !== "sql") return;
    const { site } = this.world, missing = () => refusal("statement_not_published", "ctx.sql: this statement is not in the game");
    if (!Array.isArray(parts) || !Array.isArray(values) || values.length !== parts.length - 1 || values.length > VALUES || !values.every((v) => v === null || ["string", "number", "boolean"].includes(typeof v))) throw missing();
    this.sources ??= Promise.all(Object.keys(site.scripts).map(async (path) => plainText(site.source ? await site.source(path) : await (await fetch(site.url(path))).text())));
    const last = parts.length - 1, marked = parts.map((part, i) => `${i === 0 ? "`" : "}"}${part}${i === last ? "`" : "${"}`);
    if (!(await this.sources).some((text) => marked.every((part) => text.includes(part)))) throw missing();
  }

  queue(what, caller) {
    const next = this.turn.then(() => this.work(what, caller));
    this.turn = next.catch(() => {});
    return next;
  }

  copy() {
    if (!this.isHost) return null;
    if (this.version === 0) { if (this.opening === null && this.world.site.db) this.queue({ op: "open" }, null).catch((error) => this.world.fault(error, { script: this.world.site.db, hook: "migrate" })); return null; }
    const bytes = this.tables.db.export();
    this.tables.db.run("PRAGMA foreign_keys = ON");
    return bytes;
  }

  take(bytes) {
    if (this.isHost || !(bytes instanceof Uint8Array) || !MARK.every((code, i) => bytes[i] === code)) return false;
    this.given = bytes.slice();
    this.version = 0;
    this.turn = this.turn.then(async () => { const old = this.tables; this.opening = this.tables = null; await old?.flush(); }).catch((error) => this.world.fault(error, { script: "ctx.sql", hook: "sql" }));
    return true;
  }

  async open() {
    await this.lay();
    this.version += 1;
  }

  async adopt() {
    const { given } = this, { now, kept } = this.shelves, own = await now.read();
    this.given = null;
    if (own !== null) {
      const all = (await kept.read()) ?? [], ts = Date.now();
      await kept.write([...all, { label: "before the room was taken over", bookmark: `${ts.toString(36)}-${all.length}`, ts, bytes: own }].slice(-BACKUPS));
    }
    await now.write(given);
    try { await this.tables.open(); } catch (error) {
      this.world.fault(error, { script: "ctx.sql", hook: "takeTables" });
      await now.write(own);
      this.tables = new this.tables.constructor({ shelf: now, kit: this.its.pageKit });
    }
  }

  async lay() {
    this.its ??= this.world.ports.tables ?? (await import("../../spawn/core/sql.mjs"));
    const { its } = this, { site } = this.world, id = site.id ?? "game", { Tables } = await import("../../spawn/core/sql.mjs");
    this.shelves ??= { now: its.pageShelf(id), kept: its.pageShelf(`${id}~backups`) };
    this.tables = new Tables({ shelf: this.shelves.now, kit: its.pageKit });
    if (this.given !== null) await this.adopt();
    await this.tables.open();
    if (!site.db) return;
    const module = await this.world.scripts.load(site.db);
    try { await module?.migrate?.((strings, ...values) => this.run([...strings], values, null)); } catch (error) { this.world.fault(error, { script: site.db, hook: "migrate" }); }
  }

  async work({ op, parts, values, label, target }, caller) {
    try {
      await (this.opening ??= this.open());
      if (op === "open") return undefined;
      if (op === "sql") return await this.run(parts, values, caller);
      if (op === "size") return (await this.tables.run([{ text: "SELECT page_count * page_size AS n FROM pragma_page_count(), pragma_page_size()", values: [] }])).rows[0].n;
      const kept = (await this.shelves.kept.read()) ?? [];
      if (op === "backup") return await this.backup(kept, label);
      return await this.restore(kept, target);
    } catch (error) {
      if (error instanceof Refusal) throw refusal(error.word, `ctx.sql: ${error.message}`);
      throw error.code ? error : refusal("service_unavailable", `ctx.sql: ${error.message}`);
    }
  }

  async run(parts, values, caller) {
    const { statementsOf } = await import("../../spawn/core/sql.mjs"), text = parts.reduce((all, part, i) => `${all}:v${i - 1}${part}`);
    if (caller === null && /@caller\b/.test(text)) throw refusal("statement_not_player_invocable", "ctx.sql: @caller has no player here");
    const bound = { "@caller": caller };
    values.forEach((v, i) => { bound[`:v${i}`] = typeof v === "boolean" ? Number(v) : v; });
    const { rows, changes } = await this.tables.run(statementsOf(text).map((one) => ({ text: one, values: bound })));
    if (changes > 0 || !READS.test(text)) this.version += 1;
    return { rows, changes, lastInsertRowid: changes === 0 ? 0 : (await this.tables.run([{ text: "SELECT last_insert_rowid() AS n", values: [] }])).rows[0].n };
  }

  async backup(kept, label) {
    await this.tables.open();
    const ts = Date.now(), bookmark = `${ts.toString(36)}-${kept.length}`, bytes = this.tables.db.export();
    this.tables.db.run("PRAGMA foreign_keys = ON");
    await this.shelves.kept.write([...kept, { label, bookmark, ts, bytes }].slice(-BACKUPS));
    return { label, bookmark, ts };
  }

  async restore(kept, target) {
    const said = target !== null && typeof target === "object" ? target : typeof target === "number" ? { ts: target } : { label: target };
    const one = kept.findLast((its) => (said.label === undefined ? its.ts <= said.ts : its.label === said.label || its.bookmark === said.label));
    if (one === undefined) throw refusal("not_found", "ctx.sql.restore: there is no such backup");
    clearTimeout(this.tables.due);
    this.tables.due = null;
    await this.shelves.now.write(one.bytes);
    await this.open();
    return { restoredTo: one.bookmark };
  }
}
