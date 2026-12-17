#!/usr/bin/env node
'use strict';
const fs = require('fs');

const lines = fs.readFileSync(process.argv[2], 'utf8').split('\n');
const out = { firstDoneMs: null, pipelines: null, slowCalls: [], pipelineSlow: [] };
for (const line of lines) {
  if (!line.startsWith('STARTUP-READ ')) continue;
  const at = line.indexOf('{');
  let rec = null;
  try { rec = JSON.parse(line.slice(at)); } catch (_) { out.error = 'unparseable STARTUP-READ line'; continue; }
  if (rec.error) { out.error = rec.error; continue; }
  const pipelines = rec.pipelines || {};
  out.firstDoneMs = pipelines.submits ? pipelines.submits.firstDoneMs : null;
  out.pipelines = Object.fromEntries(['shader', 'render', 'compute', 'renderAsync', 'computeAsync'].map((kind) => [kind, pipelines[kind] ? { count: pipelines[kind].count, totalMs: Math.round(pipelines[kind].ms * 10) / 10, maxMs: Math.round(pipelines[kind].max * 100) / 100 } : null]));
  out.slowCalls = (pipelines.slowCalls || []).slice(0, 10);
  out.pipelineSlow = (rec.pipelineSlow || []).slice(0, 10);
}
console.log('STARTUP-SUMMARY ' + JSON.stringify(out));
process.exit(out.firstDoneMs ? 0 : 1);
