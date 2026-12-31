import * as memory from './memory.mjs';
import { again } from '../device/again.mjs';
import { Refusal } from './refusal.mjs';
import { run } from './run.mjs';
import { changedAt } from './world.mjs';

const { byName, rowOf, state } = memory;
const KINDS = ['sql', 'data', 'playerState', 'check', 'notify', 'savi', 'request', 'odds', 'prompt', 'forget', 'voice', 'milestone', 'stat', 'score', 'rooms', 'say'];
const AT_ONCE = 6;
const WAITS_TICKS = 120;
const ANSWER_MS = 30000;
const NEWEST_IDLE_MS = 60000;
const HOLE = /\{([A-Za-z_][\w./]*)\}/g;

const desks = [];
const answers = [];
const streams = new Map();
let page = null;
let tables = null;
let streamsKept = null;
let flying = 0;

const seat = () => page;
const isMine = (thing) => state.net === null || state.net.runs(thing) === 1;
const isRoom = () => state.net === null || state.net.isHost;
const numberOf = (player) => player?.number ?? 0;

export function begin({ id = '', database = null, config = {}, toast = () => {}, shelf, dataShelf, kit, store = globalThis.localStorage ?? null, fault }) {
  desks.length = 0;
  answers.length = 0;
  for (const stream of streams.values()) stream.close();
  streams.clear();
  flying = 0;
  tables = null;
  streamsKept = null;
  page = { id, database, config, toast, shelf, dataShelf, kit, store, fault };
}

export function take(name, job, path) {
  const prop = byName.get(name);
  const kinds = job === null || typeof job !== 'object' ? [] : Object.keys(job).filter((key) => KINDS.includes(key));
  if (kinds.length !== 1) throw new Error(`${path}: export const job says one of ${KINDS.join(', ')}`);
  if (prop.entries.get('done')?.kind !== 'bool') throw new Error(`${path}: a job is done when its field done is true: its schema needs done: "bool"`);
  desks.push({ name, prop, path, job, kind: kinds[0], site: { path, line: 0, n: -2, asked: null, others: null, listed: false, toString: () => path }, open: new Set(), busy: new Set() });
}

const plainOf = (value) => (typeof value === 'object' && value !== null && !(value instanceof String) ? JSON.stringify(value) : value instanceof String ? String(value) : value);

function valueOf(desk, thing, path) {
  if (path === 'me') return String(thing.player ?? state.net?.makerOf?.(rowOf(thing)) ?? state.net?.self ?? '') || null;
  if (path === 'me.token') throw new Refusal('refused', `${desk.path}: {me.token} is signed by Spawn's server, and this copy has none`);
  const [first, ...rest] = path.split('.');
  let value = desk.prop.entries.has(first) ? thing[desk.name][first] : thing[first];
  for (const part of rest) value = value?.[part];
  return value === undefined ? undefined : plainOf(value);
}

const filled = (desk, thing, text, dress = String) => String(text).replace(HOLE, (all, path) => {
  const value = valueOf(desk, thing, path);
  return value === undefined ? all : dress(value ?? '');
});

function deep(desk, thing, value) {
  if (typeof value === 'string') return filled(desk, thing, value);
  if (Array.isArray(value)) return value.map((item) => deep(desk, thing, item));
  if (value === null || typeof value !== 'object') return value;
  return Object.fromEntries(Object.entries(value).map(([key, item]) => [key, deep(desk, thing, item)]));
}

const asBound = (value) => (typeof value === 'boolean' ? Number(value) : value ?? null);

function statement(desk, thing, text) {
  const values = [];
  return {
    text: String(text).replace(HOLE, (all, path) => {
      const value = valueOf(desk, thing, path);
      if (value === undefined) return all;
      values.push(asBound(value));
      return '?';
    }),
    values,
  };
}

function urlOf(desk, thing, text) {
  const start = /^\w+:\/\/[^/]*/.exec(text)?.[0].length ?? (text.startsWith('{') ? text.indexOf('}') + 1 : 0);
  const made = filled(desk, thing, text.slice(0, start)) + filled(desk, thing, text.slice(start), encodeURIComponent);
  try {
    return new URL(made);
  } catch {
    throw new Refusal('refused', `${desk.path}: ${made} is no address`);
  }
}

const inTime = (promise, ms) => new Promise((done, fail) => {
  const bell = setTimeout(() => fail(new Refusal('timeout', 'no answer in time')), ms);
  promise.then(done, fail).finally(() => clearTimeout(bell));
});

function newest(url) {
  let stream = streams.get(url);
  if (stream === undefined) {
    const isSocket = /^wss?:/.test(url);
    const source = isSocket ? new globalThis.WebSocket(url) : new globalThis.EventSource(url);
    stream = { last: null, waits: [], bell: null, close: () => { clearTimeout(stream.bell); source.close(); streams.delete(url); } };
    streams.set(url, stream);
    source.onmessage = ({ data }) => {
      stream.last = String(data);
      for (const { done } of stream.waits.splice(0)) done(stream.last);
    };
    const lose = () => {
      stream.close();
      for (const { fail } of stream.waits.splice(0)) fail(new Refusal('lost', `${url} closed`));
    };
    source.onerror = lose;
    if (isSocket) source.onclose = lose;
  }
  clearTimeout(stream.bell);
  stream.bell = setTimeout(stream.close, NEWEST_IDLE_MS);
  if (stream.last !== null) return Promise.resolve(stream.last);
  return inTime(new Promise((done, fail) => { stream.waits.push({ done, fail }); }), ANSWER_MS);
}

function fromJson(text) {
  try {
    const value = JSON.parse(text);
    return value !== null && typeof value === 'object' && !Array.isArray(value) ? value : {};
  } catch {
    return {};
  }
}

const answered = (desk, status, body, reads) => ({
  ...Object.fromEntries(Object.entries(fromJson(body)).filter(([key]) => !reads.has(key) && key !== 'done' && key !== 'error')),
  status, body,
});

async function request(desk, thing) {
  const asked = typeof desk.job.request === 'string' ? { url: desk.job.request } : desk.job.request;
  const reads = new Set([...JSON.stringify(asked).matchAll(HOLE)].map((found) => found[1]));
  const url = urlOf(desk, thing, asked.url);
  if (/^wss?:$/.test(url.protocol)) return newest(url.href).then((body) => answered(desk, 101, body, reads));
  if (!/^https?:$/.test(url.protocol)) throw new Refusal('refused', `${desk.path}: ${url.protocol} is not asked`);
  const body = asked.body === undefined ? undefined : typeof asked.body === 'string' ? filled(desk, thing, asked.body) : JSON.stringify(deep(desk, thing, asked.body));
  const headers = deep(desk, thing, asked.headers ?? (typeof asked.body === 'object' ? { 'content-type': 'application/json' } : {}));
  let answer;
  try {
    answer = await fetch(url, { method: asked.method ?? (body === undefined ? 'GET' : 'POST'), headers, body, credentials: 'omit', referrerPolicy: 'no-referrer', signal: AbortSignal.timeout(ANSWER_MS) });
    if (/^text\/event-stream/.test(answer.headers.get('content-type') ?? '')) {
      await answer.body?.cancel();
      return answered(desk, answer.status, await newest(url.href), reads);
    }
    return answered(desk, answer.status, await answer.text(), reads);
  } catch (error) {
    if (error instanceof Refusal) throw error;
    if (error.name === 'TimeoutError') throw new Refusal('timeout', `${url.host} did not answer in time`);
    throw new Refusal('blocked', `${url.host} did not answer this page: ${error.message}`);
  }
}

async function tablesOf() {
  if (tables === null) {
    const its = await again(() => import('./sql.mjs'));
    tables ??= new its.Tables({ text: page.database, shelf: page.shelf ?? its.pageShelf(page.id), kit: page.kit ?? its.pageKit, fault: page.fault });
  }
  return tables;
}

async function sql(desk, thing) {
  let asked = desk.job.sql;
  let once = null;
  if (typeof asked === 'object' && !Array.isArray(asked)) {
    if (!asked?.durable) throw new Refusal('refused', `${desk.path}: the tables of ${Object.keys(asked ?? {}).join()} are on Spawn's server`);
    const id = String(thing[desk.name].actionId ?? '');
    if (id === '') throw new Refusal('refused', `${desk.path}: a durable job is done once for its actionId, and it has none`);
    once = [valueOf(desk, thing, 'me') ?? '', desk.path, id];
    asked = asked.durable;
  }
  const list = [asked].flat().map((text) => statement(desk, thing, text));
  const { rows, changes } = await (await tablesOf()).run(list, once);
  return { ...rows[0], rows: JSON.stringify(rows), changes };
}

async function streamsOf() {
  if (streamsKept === null) {
    const its = await again(() => import('./data.mjs'));
    streamsKept ??= { its, streams: new its.Streams({ shelf: page.dataShelf ?? its.pageShelf(page.id) }) };
  }
  return streamsKept;
}

const OF_ONE_PLAYER = 'player';
const DATA_FIELDS = ['patch', 'actionId', 'expect', 'keys', 'prefix', 'after', 'since', 'waitMs', 'area', 'from'];

async function data(desk, thing) {
  const asked = Object.fromEntries(DATA_FIELDS.filter((name) => desk.prop.entries.has(name)).map((name) => [name, thing[desk.name][name]]));
  Object.assign(asked, deep(desk, thing, desk.job.data));
  const { scope = OF_ONE_PLAYER, set = '', op = 'get' } = asked;
  if (!['player', 'region', 'analytics', 'service'].includes(scope)) throw new Refusal('refused', `${desk.path}: there is no scope ${scope}`);
  if (asked.from) throw new Refusal('lost', `${desk.path}: what ${asked.from} publishes is on Spawn's server`);
  if (scope !== OF_ONE_PLAYER && !desk.prop.server && (op === 'save' || scope === 'analytics')) throw new Refusal('refused', `${desk.path}: only a file that says server = true may do this with ${scope} data`);
  const owner = scope === OF_ONE_PLAYER ? valueOf(desk, thing, 'me') : String(asked.area ?? '');
  if (owner === null) throw new Refusal('refused', `${desk.path}: no player is signed for this thing`);
  const { its, streams } = await streamsOf();
  const key = JSON.stringify([scope, set, owner]);
  const phase = { checkpointPhase: its.phaseOf(key) };
  if (op === 'save') return { ...phase, ...await streams.save(key, asked) };
  if (op === 'get') return { ...phase, ...await streams.get(key, asked) };
  if (op === 'watch') return streams.watch(key, asked, !(desk.prop.entries.has('waitMs') && asked.waitMs === 0));
  throw new Refusal('refused', `${desk.path}: ${op} is done with Spawn's builder tools`);
}

const marksKey = () => `spawn:${page.id}:marks`;

export function marks() {
  return { milestones: {}, stats: {}, scores: {}, ...fromJson(page?.store?.getItem(marksKey()) ?? '') };
}

function mark(change) {
  const all = marks();
  change(all);
  page.store?.setItem(marksKey(), JSON.stringify(all));
}

function milestone(desk, thing) {
  const { name = '', step = 1 } = thing[desk.name];
  let isFirst = false;
  mark(({ milestones }) => {
    isFirst = milestones[name] === undefined;
    milestones[name] = Math.max(milestones[name] ?? 0, Number(step) || 0);
  });
  const its = page.config.achievements?.[name];
  if (isFirst && its !== undefined) page.toast([its.name ?? name, its.description].filter(Boolean).join(': '));
  return {};
}

function stat(desk, thing) {
  const { name = '', value = 1 } = thing[desk.name];
  mark(({ stats }) => { stats[name] = (stats[name] ?? 0) + (Number(value) || 0); });
  return {};
}

function score(desk, thing) {
  const { board = '', value = 0 } = thing[desk.name];
  const isLow = page.config.leaderboards?.[board]?.direction === 'asc';
  mark(({ scores }) => {
    const was = scores[board];
    scores[board] = was === undefined ? value : isLow ? Math.min(was, value) : Math.max(was, value);
  });
  return {};
}

async function notify(desk, thing) {
  const { text = '', link = '', after = 0 } = thing[desk.name];
  const isHere = targetOf(desk, thing) === numberOf(state.net?.self);
  if (after > 0) await new Promise((done) => { setTimeout(done, after * 1000); });
  const { Notification } = globalThis;
  if (!isHere || Notification === undefined) throw new Refusal('lost', 'that player is not here');
  if (Notification.permission === 'default') await inTime(Notification.requestPermission(), ANSWER_MS);
  if (Notification.permission !== 'granted') throw new Refusal('blocked', 'this browser shows no notifications of this page');
  const shown = new Notification(page.config.name ?? '', { body: text });
  shown.onclick = () => {
    globalThis.focus?.();
    if (link !== '' && link !== state.net?.room?.name) state.net?.room?.join(link);
  };
  return {};
}

function targetOf(desk, thing) {
  const said = thing[desk.name]?.to ?? thing.player ?? null;
  return said === null ? 0 : numberOf(said) || (state.net?.players.here().find((player) => String(player) === String(said))?.number ?? -1);
}

async function prompt(desk, thing, grows) {
  const asked = desk.job.prompt;
  if (asked.images?.length || asked.audio?.length) throw new Refusal('refused', `${desk.path}: the browser's own model is given words alone`);
  const output = Array.isArray(asked.output) ? asked.output : [asked.output];
  const words = { system: String(asked.system ?? ''), user: filled(desk, thing, asked.user ?? ''), conversation: asked.conversation === undefined ? null : filled(desk, thing, asked.conversation) };
  return (await again(() => import('./minds.mjs'))).prompt(words, output, (name) => desk.prop.entries.get(name), grows);
}

async function odds(desk, thing) {
  const facts = {};
  const outs = new Set(Object.entries(desk.job.odds).flatMap(([field, { type, criteria }]) => (type === 'choice' ? Object.keys(criteria) : [field])));
  for (const name of desk.prop.entries.keys()) if (!outs.has(name) && name !== 'done' && name !== 'error') facts[name] = plainOf(thing[desk.name][name]);
  return (await again(() => import('./minds.mjs'))).odds(desk.job.odds, facts);
}

const away = (what) => (desk) => { throw new Refusal('lost', `${desk.path}: ${what} is on Spawn's server, and this copy has none`); };

const WORK = {
  sql, data, request, milestone, stat, score, notify, prompt, odds,
  playerState: away('a save made before Spawn 7'),
  savi: away('Savi'),
  voice: away('the voice'),
  check: async (desk, thing) => ({ checked: await (await again(() => import('../device/check.mjs'))).check(filled(desk, thing, desk.job.check)) }),
  forget: async (desk, thing) => {
    const name = filled(desk, thing, desk.job.forget);
    (await again(() => import('./minds.mjs'))).forget(name);
    return {};
  },
  rooms: (desk) => {
    if (desk.job.rooms !== true) throw new Refusal('lost', `${desk.path}: the rooms of ${desk.job.rooms} are known to Spawn's server`);
    const players = state.net?.players.here().length ?? 1;
    return { rooms: JSON.stringify([{ name: state.net?.room?.name ?? 'main', players }]), players };
  },
  say: (desk, thing) => {
    const why = state.net?.tell ? state.net.tell(filled(desk, thing, desk.job.say), thing[desk.name].channel || undefined) : 'nobody hears it';
    if (why) throw new Refusal('refused', why);
    return {};
  },
};

const isOfRoom = (desk) => desk.kind === 'sql' || (desk.kind === 'data' && (desk.job.data?.scope ?? OF_ONE_PLAYER) !== OF_ONE_PLAYER);

function does(desk, thing) {
  if (isOfRoom(desk)) return isRoom();
  if (desk.kind !== 'notify') return isMine(thing);
  const target = targetOf(desk, thing);
  const isHere = state.net?.players.here().some((player) => player.number === target);
  return isHere ? target === numberOf(state.net.self) : isMine(thing);
}

function fit(leaf, value) {
  switch (leaf.kind) {
    case 'text': return typeof value === 'string' ? value : value === null || value === undefined ? '' : JSON.stringify(value);
    case 'bool': return Boolean(value);
    case 'enum': return leaf.values.includes(value) ? value : undefined;
    case 'f32': case 'time': case 'since': case 'u8': case 'u16': case 'u32': case 'i8': case 'i16': case 'i32': {
      const number = Number(value);
      return Number.isFinite(number) ? number : undefined;
    }
    default: return undefined;
  }
}

function write(desk, thing, fields) {
  const view = thing[desk.name];
  if (view === undefined) return;
  const { rule, thing: was } = run;
  Object.assign(run, { rule: 2, add: 0, thing: null });
  try {
    for (const [name, value] of Object.entries(fields)) {
      const leaf = desk.prop.entries.get(name);
      if (leaf === undefined || leaf.leaves || leaf.many !== 0) continue;
      const next = fit(leaf, value);
      if (next !== undefined && view[name] !== next) view[name] = next;
    }
  } finally {
    Object.assign(run, { rule, add: 0, thing: was });
  }
}

function start(desk, thing) {
  desk.busy.add(thing);
  const counts = desk.kind === 'data' && desk.job.data?.op === 'watch' ? 0 : 1;
  flying += counts;
  const from = seat();
  const grows = (fields) => { if (from === page) answers.push({ desk, thing, fields, tick: state.tick, isLast: false }); };
  const ends = (fields) => {
    if (from !== page) return;
    flying -= counts;
    answers.push({ desk, thing, fields, tick: state.tick, isLast: true });
  };
  (async () => WORK[desk.kind](desk, thing, grows))().then((fields) => ends({ error: '', ...fields, done: true }), (error) => {
    if (!(error instanceof Refusal)) page.fault?.(error, desk.path);
    ends({ error: error instanceof Refusal ? error.word : 'lost', done: true });
  });
}

function deliver() {
  let kept = 0;
  for (const answer of answers) {
    const { desk, thing, fields, tick, isLast } = answer;
    const row = rowOf(thing);
    if (row !== 0 && !isOfRoom(desk) && !isMine(thing) && state.tick - tick < WAITS_TICKS) {
      state.net.claim(row);
      if (!isMine(thing)) {
        answers[kept] = answer;
        kept += 1;
        continue;
      }
    }
    if (row !== 0) write(desk, thing, fields);
    if (!isLast) continue;
    desk.busy.delete(thing);
    desk.open.delete(thing);
  }
  answers.length = kept;
}

export function tick() {
  if (desks.length === 0) return;
  if (answers.length !== 0) deliver();
  for (const desk of desks) {
    for (const thing of changedAt(desk.site, desk.name)) {
      if (desk.busy.has(thing)) continue;
      if (thing[desk.name]?.done === false) desk.open.add(thing);
      else desk.open.delete(thing);
    }
    for (const thing of desk.open) {
      const row = rowOf(thing);
      if (row === 0 || thing[desk.name] === undefined) {
        if (!desk.busy.has(thing)) desk.open.delete(thing);
      } else if (desk.busy.has(thing)) state.net?.busy?.(row);
      else if (flying < AT_ONCE && does(desk, thing)) start(desk, thing);
    }
  }
}

export const leave = () => tables?.flush();
