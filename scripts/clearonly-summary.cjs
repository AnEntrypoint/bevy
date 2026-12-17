#!/usr/bin/env node
'use strict';
const fs = require('fs');

const lines = fs.readFileSync(process.argv[2], 'utf8').split('\n');
let last = null;
for (const line of lines) {
  if (!line.startsWith('GC-WINDOW ')) continue;
  const at = line.indexOf('{');
  try { last = JSON.parse(line.slice(at)); } catch (_) { continue; }
}
const out = { display: null, medianIntervalMs: null, refreshHz: null, sampleCount: 0 };
if (last && last.display) {
  out.display = last.display;
  out.medianIntervalMs = last.display.medianIntervalMs;
  out.refreshHz = last.display.refreshHz;
  out.sampleCount = last.display.sampleCount;
  out.frameTiming = last.display.frameTiming || null;
}
console.log('CLEARONLY-SUMMARY ' + JSON.stringify(out));
process.exit(out.medianIntervalMs ? 0 : 1);
