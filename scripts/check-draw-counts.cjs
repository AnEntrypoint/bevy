#!/usr/bin/env node
'use strict';
const fs = require('fs');

const logPath = process.argv[2];
const lines = fs.readFileSync(logPath, 'utf8').split('\n');

const byName = (prefix) => {
  const out = new Map();
  for (const line of lines) {
    if (!line.startsWith(prefix + ' ')) continue;
    const brace = line.indexOf('{');
    if (brace < 0) continue;
    const name = line.slice(prefix.length + 1, brace).trim();
    try { out.set(name, JSON.parse(line.slice(brace))); } catch (_) { /* unreadable window line */ }
  }
  return out;
};

const gc = byName('GC-WINDOW');
const veg = byName('VEG-WINDOW');
const rows = [];
const labelsSeen = new Set();
let failures = 0;

for (const [name, gcWindow] of gc) {
  const calls = gcWindow.gpuCalls;
  if (!calls || !calls.frames || !calls.render) continue;
  const frames = calls.frames;
  const vegEntry = veg.get(name);
  const issued = vegEntry && typeof vegEntry.issued === 'number' ? vegEntry.issued : null;
  for (const label of Object.keys(calls.render)) labelsSeen.add(label);
  const vegLabels = Object.keys(calls.render).filter((label) => /veg/i.test(label));
  const hookedVeg = vegLabels.reduce((sum, label) => sum + calls.render[label].calls, 0) / frames;
  const ok = issued !== null && vegLabels.length > 0 && Math.abs(hookedVeg - issued) < 0.5;
  if (issued !== null && vegLabels.length > 0 && !ok) failures += 1;
  rows.push({ window: name, frames, hookedVegCallsPerFrame: +hookedVeg.toFixed(2), bevyVegIssued: issued, vegLabels, ok: vegLabels.length === 0 ? 'unknown' : ok });
}

console.log('DRAW-COUNT-CHECK ' + JSON.stringify({ windows: rows.length, failures, labelsSeen: [...labelsSeen], rows }));
if (rows.length === 0) {
  console.log('DRAW-COUNT-CHECK-RESULT unknown: no hooked windows in the log');
  process.exit(2);
}
if (rows.every((row) => row.ok === 'unknown')) {
  console.log('DRAW-COUNT-CHECK-RESULT unknown: no pass label names the vegetation draws, so the hooked count cannot be matched to bevy');
  process.exit(2);
}
console.log('DRAW-COUNT-CHECK-RESULT ' + (failures === 0 ? 'PASS' : 'FAIL'));
process.exit(failures === 0 ? 0 : 1);
