#!/usr/bin/env node
'use strict';
const fs = require('fs');

const lines = fs.readFileSync(process.argv[2], 'utf8').split('\n');
const GAP_BUDGET_MS = 1000;
const out = { firstDoneMs: null, pipelines: null, slowCalls: [], pipelineSlow: [], bakes: [], longTasks: [], slowRaf: [], frameGapMs: null };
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
  out.bakes = (pipelines.bakes || []).map((b) => ({ name: b.name, ms: Math.round(b.endMs - b.startMs), startMs: Math.round(b.startMs) }));
  out.longTasks = (pipelines.longTasks || []).slice().sort((x, y) => y.durMs - x.durMs).slice(0, 10).map((t) => ({ ms: Math.round(t.durMs), atMs: Math.round(t.epochStart) }));
  out.slowRaf = (pipelines.rafCalls || []).map((c) => ({ ms: c.endMs - c.startMs, atMs: c.startMs }));
  const builds = pipelines.builds || [];
  out.buildSegments = builds.slice(1).map((b, i) => ({ to: b.label + ':' + b.phase, ms: Math.round(b.t - builds[i].t) })).sort((x, y) => y.ms - x.ms).slice(0, 8);
  let frames = [];
  try { frames = typeof rec.frames === 'string' ? JSON.parse(rec.frames) : (rec.frames || []); } catch (_) { frames = []; }
  const frameMarks = frames.filter((e) => e && e.b !== undefined).map((e) => ({ label: e.b, phase: e.p, t: e.t }));
  if (frameMarks.length) out.buildSegments = frameMarks.slice(1).map((m, i) => ({ to: m.label + ':' + m.phase, ms: Math.round(m.t - frameMarks[i].t) })).sort((x, y) => y.ms - x.ms).slice(0, 12);
  const timeOf = (pick) => { const hit = frames.find(pick); return hit ? hit.t : null; };
  const renderEnd = timeOf((e) => e.f === 1 && e.r === 'renderEnd');
  const secondFirst = timeOf((e) => e.f === 2 && e.ev === 'first+');
  if (renderEnd !== null && secondFirst !== null) out.frameGapMs = secondFirst - renderEnd;
}
out.gapVerdict = out.frameGapMs === null ? 'unknown' : out.frameGapMs <= GAP_BUDGET_MS ? 'pass' : 'fail';
console.log('STARTUP-SUMMARY ' + JSON.stringify(out));
process.exit(out.firstDoneMs && out.gapVerdict !== 'fail' ? 0 : 1);
