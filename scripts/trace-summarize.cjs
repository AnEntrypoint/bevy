#!/usr/bin/env node
'use strict';
const fs = require('fs');
const readline = require('readline');

const file = process.argv[2];
const minLongMs = Number(process.argv[3] || 40);
const top = 40;

async function main() {
  const lines = readline.createInterface({ input: fs.createReadStream(file), crlfDelay: Infinity });
  let tMin = Infinity;
  let events = 0;
  const long = [];
  const byName = new Map();
  const runTaskByPid = new Map();
  let gcMs = 0;
  for await (const raw of lines) {
    if (raw.length < 12 || raw[0] !== '{') continue;
    let e;
    try { e = JSON.parse(raw.endsWith(',') ? raw.slice(0, -1) : raw); } catch (_) { continue; }
    events += 1;
    if (typeof e.ts === 'number' && e.ts < tMin) tMin = e.ts;
    if (e.ph !== 'X' || typeof e.dur !== 'number') continue;
    const durMs = e.dur / 1000;
    if (durMs >= 4) byName.set(e.name, (byName.get(e.name) || 0) + durMs);
    if (e.name === 'RunTask') runTaskByPid.set(e.pid, (runTaskByPid.get(e.pid) || 0) + durMs);
    if (/GC/.test(e.name)) gcMs += durMs;
    if (durMs >= minLongMs) {
      long.push({ name: e.name, pid: e.pid, tid: e.tid, ts: e.ts, durMs: +durMs.toFixed(1), fn: e.args && e.args.data ? (e.args.data.functionName || e.args.data.url || e.args.data.reason || null) : null, args: e.args && e.args.data ? { url: e.args.data.url, line: e.args.data.lineNumber, column: e.args.data.columnNumber } : null });
    }
  }
  long.sort((a, b) => b.durMs - a.durMs);
  const summary = {
    file, events, tMinUs: tMin,
    longCount: long.length,
    longest: long.slice(0, top).map((e) => ({ ...e, atMs: +((e.ts - tMin) / 1000).toFixed(0), ts: undefined })),
    msByName: [...byName.entries()].sort((a, b) => b[1] - a[1]).slice(0, 25).map(([n, ms]) => [n, +ms.toFixed(0)]),
    runTaskMsByPid: [...runTaskByPid.entries()].sort((a, b) => b[1] - a[1]).slice(0, 6).map(([p, ms]) => [p, +ms.toFixed(0)]),
    gcMs: +gcMs.toFixed(0),
  };
  fs.writeFileSync(file.replace(/\.json$/, '') + '.analysis.json', JSON.stringify(summary, null, 1));
  console.log('TRACE-ANALYSIS ' + JSON.stringify({ events, longCount: long.length, longest: summary.longest.slice(0, 12), msByName: summary.msByName.slice(0, 12), runTaskMsByPid: summary.runTaskMsByPid, gcMs: summary.gcMs }));
}

main().catch((error) => { console.log('TRACE-ANALYSIS {"error":' + JSON.stringify(String(error && error.message || error)) + '}'); process.exitCode = 1; });
