import { desk, detailOf, newId, dropId, bytesOf, isView, tell } from "./desk.mjs";
import * as world from "../core/world.mjs";

const USAGE = 4 | 8 | 16 | 32 | 64 | 128 | 256;
export const buffers = new Map();
const byArray = new Map();

export function addBuffers(path, table) {
  for (const name in table ?? {}) {
    const given = table[name], had = buffers.get(name);
    if (had && had.given === given) { had.table = table; continue; }
    if (had) forget(had);
    buffers.set(name, { name, path, table, given, live: typeof given === "function", array: null, long: 0, isWritten: had?.isWritten === true, id: 0, size: 0, gen: 0, least: had?.least ?? 16, detail: NaN, previous: null });
  }
}

const loosen = (b) => { const set = byArray.get(b.array); if (set) { set.delete(b); if (set.size === 0) byArray.delete(b.array); } };
function forget(b) { loosen(b); if (b.id) dropId("buffer", b.id); if (b.previous) { dropId("buffer", b.previous.id); b.previous = null; } b.id = 0; desk.gen++; }

export function dropBuffers(path) { for (const [name, b] of buffers) if (b.path === path) { forget(b); buffers.delete(name); } }

function renew(b) {
  const now = b.table[b.name], kept = isView(now) && now.begins > 0 && b.isWritten && b.id !== 0 && b.array !== null ? { id: b.id, size: b.size, long: b.long } : null; b.given = now; b.live = typeof now === "function"; if (b.id === 0) return;
  if (kept) { b.id = 0; b.least = 16; }
  settle(b, kept !== null); if (!kept) return;
  desk.engine.draw_submit(); desk.engine.draw_copy(true, kept.id, b.id); desk.engine.draw_submit(); dropId("buffer", kept.id); const from = Math.min(now.begins * now.BYTES_PER_ELEMENT, kept.long); if (from < now.byteLength) send(b, from, now.byteLength - from);
}
export function renewBuffers() { for (const b of buffers.values()) { const now = b.table[b.name]; if (now !== b.given && now !== undefined && now !== null) renew(b); } }

function settle(b, isKept = false) {
  let is = b.given;
  if (b.live) { try { is = b.given(detailOf(b.path)); } catch (error) { tell(error, b.path + ": buffers." + b.name); is = b.array ?? b.size; } }
  if (isView(is)) {
    if (b.array !== is) {
      loosen(b); b.array = is; b.long = is.byteLength;
      let set = byArray.get(is); if (!set) byArray.set(is, (set = new Set())); set.add(b); b.fresh = true;
    }
    is = is.buffer.detached ? b.size : is.byteLength;
  } else if (typeof is !== "number" || !Number.isFinite(is)) { tell(new Error("buffers." + b.name + " is neither a typed array nor a number of bytes"), b.path); is = 16; }
  const size = Math.ceil(Math.max(is, b.least, 16) / 16) * 16;
  if (size > (desk.limits.maxBufferSize ?? Infinity)) { tell(new Error("buffers." + b.name + " asks " + size + " bytes and this device's buffers end at " + desk.limits.maxBufferSize), b.path); return; }
  if (!b.id || size !== b.size) {
    b.id ||= newId("buffer"); b.size = size; b.born = desk.frame; desk.engine.draw_buffer(b.id, size, USAGE); b.gen = ++desk.gen; b.fresh = b.array !== null;
    if (b.previous) { desk.engine.draw_buffer(b.previous.id, size, USAGE); b.previous.gen = b.gen; }
  }
  if (b.fresh) { b.fresh = false; if (!isKept) send(b, 0, b.array.byteLength); }
}

function send(b, from, size) {
  const bytes = bytesOf(b.array), start = from & ~3, end = Math.min(bytes.length, (from + size + 3) & ~3);
  if (end <= start) return; b.sent = desk.frame;
  let part = bytes.subarray(start, end);
  if (part.length & 3) { const whole = new Uint8Array((part.length + 3) & ~3); whole.set(part); part = whole; }
  desk.engine.draw_write(b.id, start, part);
}

const UNFED_BYTES = 65536;
export function zerosOf(name) {
  console.warn("the uniform '" + name + "' is declared by a shader and in no file's buffers: it reads as zeros");
  addBuffers("", { [name]: UNFED_BYTES });
  return bufferOf(name);
}

export function bufferOf(name, least = 16) {
  const b = buffers.get(name); if (!b) return null;
  if (least > b.least) { b.least = least; if (b.id && b.size < least) settle(b); }
  if (!b.id) settle(b);
  return b;
}

export function previousOf(name, least) {
  const b = bufferOf(name, least); if (!b) return null;
  if (!b.previous) { b.previous = { id: newId("buffer"), gen: b.gen }; desk.engine.draw_buffer(b.previous.id, b.size, USAGE); }
  return b.previous;
}

export function settleBuffers() { renewBuffers(); for (const b of buffers.values()) if (b.id && b.live) settle(b); }

export function writeBuffer(array, offset = 0, count = undefined) {
  if (!isView(array)) throw new TypeError("gpu.writeBuffer takes a typed array of a file's buffers");
  if (!desk.engine) return;
  let set = byArray.get(array); if (!set) { renewBuffers(); set = byArray.get(array); } const wide = array.BYTES_PER_ELEMENT, long = (count ?? array.length - offset) * wide;
  if (set) for (const b of set) if (b.id) send(b, offset * wide, long);
}

export const arrayBuffer = (array) => { if (!byArray.has(array)) renewBuffers(); for (const b of buffers.values()) if (!b.id && (b.given === array || b.live)) settle(b); for (const b of byArray.get(array) ?? []) return b; return null; };

export function readBuffer(array, offset = 0, count = undefined, written = false, then = undefined) {
  if (then === undefined) return readSoon(array, offset, count);
  readSoon(array, offset, count).then(typeof then === "function" ? then : undefined).catch((error) => tell(error, "gpu.readBuffer"));
  return true;
}
function readSoon(array, offset, count) {
  return new Promise((done, fails) => {
    const b = arrayBuffer(array); if (!b) return fails(new Error("gpu.readBuffer: that array is in no file's buffers"));
    const wide = array.BYTES_PER_ELEMENT, from = offset * wide, long = Math.min((count ?? array.length - offset) * wide, b.size - from), start = from & ~3, size = ((from + long + 3) & ~3) - start;
    if (long <= 0) return done(array);
    const asked = desk.engine.draw_read_buffer(b.id, start, size, (bytes) => {
      if (bytes === null) return fails(new Error("gpu.readBuffer: this device answered nothing"));
      bytesOf(array).set(bytes.subarray(from - start, from - start + long), from); done(array);
    });
    if (!asked) fails(new Error("gpu.readBuffer: buffers." + b.name + " is not on this device"));
  });
}

const lists = new Map();
export function listOf(name, having) {
  let l = lists.get(name);
  if (!l || l.having !== having) { l = { name, having, id: l?.id ?? newId("buffer"), room: 0, rows: new Uint32Array(0), count: -1, gen: 0 }; lists.set(name, l); }
  if (l.room === 0) fill(l);
  return l;
}
function fill(l) {
  const count = l.having.length; let at = 1, news = count !== l.count;
  if (count + 1 > l.room) { l.room = Math.max(16, 2 * (count + 1)); const rows = new Uint32Array(l.room); rows.set(l.rows); l.rows = rows; desk.engine.draw_buffer(l.id, 4 * l.room, USAGE); l.born = desk.frame; l.gen = ++desk.gen; news = true; }
  l.rows[0] = l.count = count;
  for (const thing of l.having) { const row = world.rowOf(thing); if (l.rows[at] !== row) { l.rows[at] = row; news = true; } at++; }
  if (news) l.sent = desk.frame; if (news) desk.engine.draw_write(l.id, 0, bytesOf(l.rows).subarray(0, 4 * at));
}
export function settleListed() { for (const l of lists.values()) fill(l); }

export function remakeBuffers(since) { for (const b of buffers.values()) if (b.id && b.born >= since) { b.size = 0; settle(b); } for (const l of lists.values()) if (l.room > 0 && l.born >= since) { l.room = 0; fill(l); } }
export const sentAt = (name) => Math.max(buffers.get(name)?.sent ?? 0, lists.get(name)?.sent ?? 0);
export function ownBuffer(bytes, size = bytes.byteLength) { const id = newId("buffer"); desk.engine.draw_buffer(id, Math.ceil(size / 16) * 16, USAGE); if (bytes) desk.engine.draw_write(id, 0, bytesOf(bytes)); return id; }
