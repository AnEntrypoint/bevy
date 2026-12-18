#!/usr/bin/env node
'use strict';
const fs = require('fs');
const path = require('path');

const logPath = process.argv[2];
const lines = fs.readFileSync(logPath, 'utf8').split('\n');

const byName = (prefix, open) => {
  const out = new Map();
  for (const line of lines) {
    if (!line.startsWith(prefix + ' ')) continue;
    const at = line.indexOf(open);
    if (at < 0) continue;
    const name = line.slice(prefix.length + 1, at).trim();
    try { out.set(name, JSON.parse(line.slice(at))); } catch (_) { /* unreadable window line */ }
  }
  return out;
};

const gc = byName('GC-WINDOW', '{');
const veg = byName('VEG-WINDOW', '{');
const atlas = byName('ATLAS-CULL-WINDOW', '{');
if (![...gc.values()].some((entry) => entry && entry.gpuCalls && entry.gpuCalls.frames > 0)) {
  const dir = path.dirname(process.argv[2]);
  const sinkFiles = fs.readdirSync(dir).filter((f) => f.startsWith('inspector-records-') && f.endsWith('.jsonl'));
  for (const file of sinkFiles) {
    const window = file.slice('inspector-records-'.length, -'.jsonl'.length);
    for (const line of fs.readFileSync(path.join(dir, file), 'utf8').split('\n')) {
      if (!line.trim()) continue;
      let entry = null;
      try { entry = JSON.parse(line); } catch (_) { continue; }
      const perf = (entry.records || []).find((r) => r && r.tab === 'Performance');
      if (!perf || !perf.gc || !(perf.gc.frames > 0)) continue;
      gc.set(window, { gpuCalls: perf.gc });
      try { veg.set(window, JSON.parse(perf.veg)); } catch (_) { /* no vegetation record */ }
      try { atlas.set(window, JSON.parse(perf.atlas)); } catch (_) { /* no atlas record */ }
    }
  }
}
const spikeWindows = byName('SPIKES-WINDOW', '[');

const GRID = (atlasWindow) => (atlasWindow && typeof atlasWindow.gridIndices === 'number' ? atlasWindow.gridIndices : null);
const rangeOf = (value) => (Array.isArray(value) && value.length === 2 ? value : null);
const within = (value, range) => value >= range[0] - 0.5 && value <= range[1] + 0.5;

const checks = [];
let failures = 0;
let unknowns = 0;

for (const [name, gcWindow] of gc) {
  const calls = gcWindow.gpuCalls;
  if (!calls || !calls.frames || !calls.render) continue;
  const frames = calls.frames;
  const atlasWindow = atlas.get(name) || null;
  const gridIndices = GRID(atlasWindow);

  console.log('PASS-TABLE ' + name + ' frames=' + frames);
  console.log('label | draws/frame | indirect/frame | atlas-draws/frame | dispatches/frame | gpu ms/frame');
  for (const [label, row] of Object.entries(calls.render)) {
    const indirect = row.indirect / frames;
    const drawsPerFrame = (row.calls - row.indirect) / frames;
    const atlasApplies = /main_opaque|cascade/.test(label);
    const atlasPerFrame = atlasApplies && gridIndices !== null && row.byCount ? (row.byCount[gridIndices] || 0) / frames : null;
    const gpuMs = calls.gpuMs && typeof calls.gpuMs[label] === 'number' ? (calls.gpuMs[label] / frames).toFixed(3) : 'unknown';
    console.log(label + ' | ' + drawsPerFrame.toFixed(2) + ' | ' + indirect.toFixed(2) + ' | ' + (atlasApplies ? (atlasPerFrame === null ? 'unknown' : atlasPerFrame.toFixed(2)) : 'n/a') + ' | - | ' + gpuMs);
  }
  for (const [label, row] of Object.entries(calls.compute || {})) {
    console.log(label + ' | - | ' + (row.indirect / frames).toFixed(2) + ' | - | ' + (row.calls / frames).toFixed(2));
  }

  const vegLabels = Object.keys(calls.render).filter((label) => /veg/i.test(label));
  const issued = veg.get(name) && typeof veg.get(name).issued === 'number' ? veg.get(name).issued : null;
  if (vegLabels.length === 0 && issued === 0) {
    checks.push({ window: name, check: 'vegetation', verdict: 'pass', reason: 'no vegetation issued in this window' });
  } else if (vegLabels.length === 0 || issued === null) {
    checks.push({ window: name, check: 'vegetation', verdict: 'unknown', reason: vegLabels.length === 0 ? 'no pass label names the vegetation draws' : 'no issued count' });
    unknowns += 1;
  } else {
    const hooked = vegLabels.reduce((sum, label) => sum + calls.render[label].calls, 0) / frames;
    const ok = Math.abs(hooked - issued) < 0.5;
    if (!ok) failures += 1;
    checks.push({ window: name, check: 'vegetation', hooked: +hooked.toFixed(2), bevy: issued, verdict: ok ? 'pass' : 'FAIL' });
  }

  if (gridIndices === null || !atlasWindow) {
    checks.push({ window: name, check: 'atlas', verdict: 'unknown', reason: 'no ATLAS-CULL-WINDOW' });
    unknowns += 1;
    continue;
  }
  const atlasCalls = (label) => (calls.render[label] && calls.render[label].byCount ? (calls.render[label].byCount[gridIndices] || 0) / frames : 0);
  const mainLabel = Object.keys(calls.render).find((label) => /main_opaque/.test(label));
  const perView = rangeOf(atlasWindow.mainDraws) !== null;
  const mainRange = perView ? rangeOf(atlasWindow.mainDraws) : rangeOf(atlasWindow.mainLevels);
  if (!mainLabel || !mainRange) {
    checks.push({ window: name, check: 'atlas main', verdict: 'unknown', reason: !mainLabel ? 'no main_opaque label' : 'no published main level range' });
    unknowns += 1;
  } else {
    const hooked = atlasCalls(mainLabel);
    const ok = within(hooked, mainRange);
    if (!ok) failures += 1;
    checks.push({ window: name, check: 'atlas main', label: mainLabel, hooked: +hooked.toFixed(2), [perView ? 'draws' : 'levels']: mainRange, verdict: ok ? 'pass' : 'FAIL' });
  }
  const cascadeRange = perView ? rangeOf(atlasWindow.cascadeDraws) : rangeOf(atlasWindow.cascadeLevels);
  const cascadeLabels = Object.keys(calls.render).filter((label) => /cascade/.test(label));
  if (cascadeLabels.length === 0 || !cascadeRange) {
    checks.push({ window: name, check: 'atlas cascades', verdict: 'unknown', reason: cascadeLabels.length === 0 ? 'no cascade labels' : 'no published cascade level range' });
    unknowns += 1;
  } else {
    for (const label of cascadeLabels) {
      const hooked = atlasCalls(label);
      const ok = within(hooked, cascadeRange);
      if (!ok) failures += 1;
      checks.push({ window: name, check: 'atlas cascade', label, hooked: +hooked.toFixed(2), [perView ? 'draws' : 'levels']: cascadeRange, cascadeVisible: rangeOf(atlasWindow.cascadeVisible), verdict: ok ? 'pass' : 'FAIL' });
    }
  }
}

const spikes = [];
for (const [, list] of spikeWindows) {
  if (!Array.isArray(list)) continue;
  for (const entry of list) if (entry && typeof entry.frame === 'number') spikes.push(entry);
}
const seen = new Map();
for (const entry of spikes) seen.set(entry.frame, entry);
const longest = [...seen.values()].sort((a, b) => b.dtMs - a.dtMs).slice(0, 5).map((entry) => ({
  frame: entry.frame,
  dtMs: entry.dtMs,
  topSections: Object.entries(entry.sectionsMs || {}).sort((a, b) => b[1] - a[1]).slice(0, 3),
  sched: entry.schedMs,
}));
console.log('SPIKES-TOP ' + JSON.stringify(longest));
console.log('DRAW-COUNT-CHECK ' + JSON.stringify(checks));

if (checks.length === 0) {
  console.log('DRAW-COUNT-RESULT unknown: no hooked window in the log');
  process.exit(2);
}
if (failures > 0) {
  console.log('DRAW-COUNT-RESULT FAIL (' + failures + ' mismatches)');
  process.exit(1);
}
if (unknowns > 0) {
  console.log('DRAW-COUNT-RESULT unknown (' + unknowns + ' checks had no data)');
  process.exit(2);
}
console.log('DRAW-COUNT-RESULT PASS');
process.exit(0);
