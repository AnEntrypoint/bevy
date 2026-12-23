import { createHash } from "node:crypto";
import { closeSync, copyFileSync, existsSync, mkdirSync, openSync, readFileSync, renameSync, rmSync, statSync, truncateSync, writeFileSync, writeSync } from "node:fs";
import net from "node:net";
import { dirname, join } from "node:path";

net.setDefaultAutoSelectFamilyAttemptTimeout?.(5000);

export const ORIGIN = "https://www.spawn.co";
export const sha = (bytes) => createHash("sha256").update(bytes).digest("hex");
const rest = (ms) => new Promise((ok) => setTimeout(ok, ms));
const limits = { atOnce: 1, rate: 0, from: 0, taken: 0 };

export function setLimits({ atOnce = 1, rate = 0 }) { Object.assign(limits, { atOnce, rate, from: 0, taken: 0 }); }
export function rateOf(text) {
  const said = /^(\d+(?:\.\d+)?)([km]?)$/i.exec(String(text)), value = said ? Math.floor(Number(said[1]) * { "": 1, k: 1000, m: 1000000 }[said[2].toLowerCase()]) : 0;
  if (value < 1) throw new Error(`--rate ${text}: say bytes a second, such as 60k`);
  return value;
}
async function paced(count) {
  if (!limits.rate) return;
  const now = performance.now(), free = limits.from + (limits.taken / limits.rate) * 1000;
  if (!limits.from || now > free + 1000) { limits.from = now; limits.taken = 0; }
  limits.taken += count;
  const wait = limits.from + (limits.taken / limits.rate) * 1000 - now;
  if (wait > 0) await rest(wait);
}

export function keep(path, bytes) {
  mkdirSync(dirname(path), { recursive: true });
  const part = `${path}.${process.pid}.part`;
  writeFileSync(part, bytes);
  renameSync(part, path);
}

async function open(url, options, ms) {
  const stop = new AbortController(), bell = { at: setTimeout(() => stop.abort(), ms) };
  const again = () => { clearTimeout(bell.at); bell.at = setTimeout(() => stop.abort(), ms); };
  try {
    const answer = await fetch(url, { ...options, signal: stop.signal });
    return { answer, async *body() { if (answer.body) for await (const part of answer.body) { clearTimeout(bell.at); await paced(part.length); yield part; again(); } }, end() { clearTimeout(bell.at); stop.abort(); } };
  } catch (error) { clearTimeout(bell.at); throw error; }
}

const busy = (status) => status === 429 || status >= 500;
const pathOf = (url) => new URL(url).pathname;
const word = (error) => error.cause?.code ?? error.name ?? "failed";
const pause = (answer, k) => { const after = Number(answer?.headers.get("retry-after")); return after > 0 ? Math.min(after, 120) * 1000 : (answer?.status === 429 ? 10000 : 1500) * (k + 1); };

export async function ask(url, options = {}, { tries = 4, ms = 60000 } = {}) {
  let last;
  for (let k = 0; k < tries; k++) {
    let door, wait = pause(null, k);
    try {
      door = await open(url, options, ms);
      const { answer } = door;
      if (!busy(answer.status)) { const parts = []; for await (const part of door.body()) parts.push(part); return { status: answer.status, bytes: Buffer.concat(parts), headers: answer.headers }; }
      last = new Error(`${pathOf(url)}: HTTP ${answer.status}`);
      wait = pause(answer, k);
    } catch (error) { last = new Error(`${pathOf(url)}: ${word(error)}`); } finally { door?.end(); }
    if (k + 1 < tries) await rest(wait);
  }
  throw last;
}

const sizeOf = (headers, status) => { const whole = status === 206 ? /\/(\d+)\s*$/.exec(headers.get("content-range") ?? "")?.[1] : headers.get("content-encoding") ? undefined : headers.get("content-length"); return whole === undefined || whole === null ? null : Number(whole); };
const none = (answer) => [204, 404, 410].includes(answer.status) || (answer.status === 200 && answer.headers.get("content-length") === "0");
const page = (answer) => /text\/html/.test(answer.headers.get("content-type") ?? "");

export async function measure(url, { tries = 2, ms = 30000 } = {}) {
  let last;
  for (let k = 0; k < tries; k++) {
    let door;
    try {
      door = await open(url, { headers: { range: "bytes=0-63", "accept-encoding": "identity" } }, ms);
      const { answer } = door;
      if (none(answer)) return null;
      if ((answer.status === 200 || answer.status === 206) && !page(answer)) {
        let head = Buffer.alloc(0);
        for await (const part of door.body()) { head = Buffer.concat([head, part.subarray(0, 64)]); if (head.length >= 24) break; }
        return { bytes: sizeOf(answer.headers, answer.status), etag: answer.headers.get("etag") ?? "", ...(head.length >= 24 && head.toString("latin1", 1, 4) === "PNG" ? { wide: head.readUInt32BE(16), high: head.readUInt32BE(20) } : {}) };
      }
      last = new Error(`${pathOf(url)}: HTTP ${answer.status}`);
      if (!busy(answer.status)) break;
    } catch (error) { last = new Error(`${pathOf(url)}: ${word(error)}`); } finally { door?.end(); }
    if (k + 1 < tries) await rest(1500);
  }
  throw last;
}

const alive = (pid) => { try { process.kill(pid, 0); return true; } catch (error) { return error.code === "EPERM"; } };
async function alone(path, fn) {
  const lock = `${path}.lock`;
  mkdirSync(dirname(path), { recursive: true });
  for (;;) {
    try { writeFileSync(lock, String(process.pid), { flag: "wx" }); break; } catch (error) { if (error.code !== "EEXIST") throw error; }
    let owner = 0;
    try { owner = Number(readFileSync(lock, "utf8")); } catch { continue; }
    if (owner !== process.pid && owner > 0 && !alive(owner)) rmSync(lock, { force: true }); else await rest(500);
  }
  try { return await fn(); } finally { rmSync(lock, { force: true }); }
}

export class Shelf {
  constructor(cache) { this.cache = cache; this.list = join(cache, "etags.json"); this.known = existsSync(this.list) ? JSON.parse(readFileSync(this.list, "utf8")) : {}; this.coming = new Map(); }
  at(key) { return join(this.cache, sha(key).slice(0, 2), sha(key)); }
  same(etag, bytes) { const key = /^"/.test(etag) && this.known[etag], path = key && join(this.cache, key.slice(0, 2), key); return path && existsSync(path) && bytes !== null && statSync(path).size === bytes ? path : null; }
  learn(etag, path) { if (!/^"/.test(etag)) return; const now = existsSync(this.list) ? JSON.parse(readFileSync(this.list, "utf8")) : {}; this.known = { ...now, ...this.known, [etag]: path.slice(-64) }; keep(this.list, JSON.stringify(this.known)); }

  async bring(key, url, { stalls = 3, ms = 60000 } = {}) {
    const path = this.at(key);
    return alone(path, async () => {
      if (existsSync(path) && statSync(path).size > 0) return path;
      const part = `${path}.part`, about = `${path}.part.json`;
      const drop = () => { rmSync(part, { force: true }); rmSync(about, { force: true }); };
      let last, idle = 0;
      while (idle < stalls) {
        let had = existsSync(part) && existsSync(about) ? statSync(part).size : 0, door, wait = pause(null, idle), mine = null;
        const from = had, was = had ? JSON.parse(readFileSync(about, "utf8")) : null;
        try {
          door = await open(url, { headers: { "accept-encoding": "identity", ...(had ? { range: `bytes=${had}-` } : {}) } }, ms);
          const { answer } = door, { status, headers } = answer;
          if (none(answer)) { drop(); keep(path, Buffer.alloc(0)); return null; }
          if (status === 416) { drop(); idle++; last = new Error("the kept part does not fit"); continue; }
          if (busy(status)) { last = new Error(`HTTP ${status}`); wait = pause(answer, idle); }
          else if ((status !== 200 && status !== 206) || page(answer)) { drop(); throw Object.assign(new Error(`HTTP ${status}${page(answer) ? " with a page" : ""}`), { final: true }); }
          else {
            const etag = headers.get("etag") ?? "", bytes = sizeOf(headers, status), first = status === 206 ? Number(/bytes (\d+)-/.exec(headers.get("content-range") ?? "")?.[1] ?? NaN) : 0;
            const other = this.coming.get(etag);
            if (/^"/.test(etag) && other && other.path !== path) { door.end(); await other.done; }
            const twin = this.same(etag, bytes);
            if (twin && twin !== path) { door.end(); drop(); copyFileSync(twin, `${path}.${process.pid}.part`); renameSync(`${path}.${process.pid}.part`, path); return path; }
            if (other && other.path !== path) { idle++; last = new Error("its twin did not arrive"); continue; }
            if (/^"/.test(etag)) { let ends; const done = new Promise((ok) => { ends = ok; }); mine = { etag, path, done, ends }; this.coming.set(etag, mine); }
            if (had && (was.etag !== etag || was.bytes !== bytes || (status === 206 && first !== had))) { drop(); had = 0; if (status === 206) { last = new Error("the file changed while it came"); idle++; continue; } }
            writeFileSync(about, JSON.stringify({ url, etag, bytes }));
            if (!existsSync(part)) writeFileSync(part, "");
            truncateSync(part, had);
            const file = openSync(part, "r+");
            let at = first;
            try { for await (const piece of door.body()) { const skip = Math.max(0, had - at); if (skip < piece.length) { writeSync(file, piece, skip, piece.length - skip, at + skip); had = at + piece.length; } at += piece.length; } } finally { closeSync(file); }
            if (bytes !== null && at !== bytes) throw new Error(`cut short at ${at} of ${bytes} bytes`);
            if (at === 0) { drop(); keep(path, Buffer.alloc(0)); return null; }
            renameSync(part, path);
            rmSync(about, { force: true });
            this.learn(etag, path);
            return path;
          }
        } catch (error) { if (error.final) throw error; last = /^(cut short|HTTP)/.test(error.message) ? error : new Error(word(error)); } finally { door?.end(); if (mine) { this.coming.delete(mine.etag); mine.ends(); } }
        idle = had > from ? 0 : idle + 1;
        if (idle < stalls) await rest(wait);
      }
      const kept = existsSync(part) ? statSync(part).size : 0;
      throw new Error(`${last.message}${kept ? `; ${kept} bytes are kept, and the next run goes on from there` : ""}`);
    });
  }
}

export async function each(list, fn, atOnce = limits.atOnce) {
  let next = 0;
  await Promise.all(Array.from({ length: Math.min(atOnce, list.length) }, async () => { while (next < list.length) { const i = next++; await fn(list[i], i); } }));
}
