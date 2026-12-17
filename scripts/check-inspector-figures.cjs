#!/usr/bin/env node
'use strict';
const fs = require('fs');

const lines = fs.readFileSync(process.argv[2], 'utf8').split('\n');
const EXPECTED_TABS = ['Performance', 'GPU Passes', 'Frame Graph', 'Scene', 'Memory', 'Textures', 'Multiplayer', 'Log', 'Jobs', 'Terrain', 'Fields', 'World', 'ECS', 'Physics', 'Vibes', 'Parameters', 'Diagnostic'];
const KINDS = ['tree', 'rock', 'grass'];
const BAKE = /veg_atlas|atlas_capture|atlas_mip|bake/i;
const SHADOW = /shadow|prepass/i;
const VEG = /^veg_draw/;

const parseJson = (text) => {
  if (text === null || text === undefined) return null;
  if (typeof text !== 'string') return text;
  try { return JSON.parse(text); } catch (_) { return null; }
};

const rows = [];
let failures = 0;
let unknowns = 0;
const record = (window, figure, actual, expected, verdict) => {
  rows.push({ window, figure, actual, expected, verdict });
  if (verdict === 'FAIL') failures += 1;
  if (verdict === 'unknown') unknowns += 1;
};
const near = (actual, expected, abs, rel) => Math.abs(actual - expected) <= abs + rel * Math.abs(expected);
const judge = (window, figure, actual, expected, abs, rel) => {
  if (expected === null || expected === undefined) return record(window, figure, actual ?? null, null, actual === null || actual === undefined ? 'pass' : 'unknown');
  if (typeof actual !== 'number' || Number.isNaN(actual)) return record(window, figure, actual ?? null, expected, 'FAIL');
  return record(window, figure, actual, expected, near(actual, expected, abs, rel) ? 'pass' : 'FAIL');
};
const tileValue = (metrics, name) => {
  const m = (metrics || []).find((x) => x.name === name);
  if (!m) return undefined;
  const body = m.text.split(name).join('');
  if (/unsupported|unknown/.test(body)) return null;
  const n = /-?\d+(?:\.\d+)?/.exec(body);
  return n ? Number(n[0]) : null;
};
const textNumber = (text, pattern) => {
  const m = pattern.exec(text || '');
  if (!m) return undefined;
  const raw = m[1].trim();
  if (/unknown|unsupported/.test(raw)) return null;
  const n = /-?\d+(?:\.\d+)?/.exec(raw);
  return n ? Number(n[0]) : null;
};

const sumRows = (table, keep) => Object.entries(table || {}).filter(([label]) => keep(label)).reduce((acc, [, row]) => {
  acc.calls += row.calls || 0;
  acc.indirect += row.indirect || 0;
  acc.triangles += row.triangles || 0;
  return acc;
}, { calls: 0, indirect: 0, triangles: 0 });

const truth = (gc, vegText, atlasText) => {
  if (!gc || !gc.frames) return null;
  const f = gc.frames;
  const main = sumRows(gc.render, (l) => !BAKE.test(l) && !SHADOW.test(l) && !VEG.test(l));
  const veg = sumRows(gc.render, (l) => !BAKE.test(l) && VEG.test(l));
  const shadow = sumRows(gc.render, (l) => !BAKE.test(l) && SHADOW.test(l));
  const compute = sumRows(gc.compute, () => true);
  const v = parseJson(vegText);
  const vegTriangles = v && Array.isArray(v.slotTriangles) ? KINDS.reduce((sum, k, i) => sum + (Number(v[k]) > 0 ? Number(v.slotTriangles[i]) : 0), 0) : null;
  const a = parseJson(atlasText);
  const gpuMs = gc.gpuTimingEnabled ? Object.values(gc.gpuMs || {}).reduce((x, y) => x + y, 0) / f : null;
  return {
    gc,
    f,
    draws: (main.calls + veg.calls) / f,
    shadowDraws: shadow.calls / f,
    dispatches: compute.calls / f,
    triangles: vegTriangles === null ? null : main.triangles / f + vegTriangles,
    shadowTriangles: shadow.indirect > 0 ? null : shadow.triangles / f,
    mainDrawnTriangles: a && a.hasView && a.gridIndices ? a.visible * a.gridIndices / 3 : null,
    gpuMs,
    gpuTimingEnabled: Boolean(gc.gpuTimingEnabled),
  };
};

const records = [];
const truncated = [];
const shotLines = [];
for (const line of lines) {
  if (line.startsWith('INSPECTOR-SHOT ')) shotLines.push(line.slice('INSPECTOR-SHOT '.length));
  if (!line.startsWith('INSPECTOR-TAB ')) continue;
  const at = line.indexOf('{');
  if (at < 0) continue;
  const body = parseJson(line.slice(at));
  const window = line.slice('INSPECTOR-TAB '.length, at).trim();
  if (body && body.tab) records.push({ window, body });
  else truncated.push({ window, length: line.length });
}

for (const t of truncated) record(t.window, 'INSPECTOR-TAB line (' + t.length + ' chars): parse', 'truncated JSON', 'complete record', 'FAIL');
const windows = [...new Set(records.map((r) => r.window))];
if (windows.length === 0) windows.push('no-window');
for (const window of windows) {
  for (const tab of EXPECTED_TABS) {
    const hit = records.find((r) => r.window === window && r.body.tab === tab);
    if (!hit) record(window, 'tab ' + tab + ': read', 'missing', 'read', 'FAIL');
    else if (hit.body.error) record(window, 'tab ' + tab + ': read', hit.body.error, 'read', 'FAIL');
    else if (hit.body.title !== tab) record(window, 'tab ' + tab + ': read', 'panel title ' + JSON.stringify(hit.body.title), 'read', 'FAIL');
    else record(window, 'tab ' + tab + ': read', 'read', 'read', 'pass');
  }
  const shot = shotLines.find((s) => s.startsWith(window + ' '));
  record(window, 'Performance screenshot', shot ? shot.slice(window.length + 1) : 'missing', 'saved', shot && /saved/.test(shot) ? 'pass' : 'FAIL');
}

for (const { window, body } of records) {
  const tag = body.tab;
  if (body.error) continue;
  const gt = truth(body.gc, body.veg, body.atlas);
  if (!gt) {
    record(window, tag + ': hook window', null, null, 'unknown');
    continue;
  }
  const m = body.metrics || [];
  const note = body.note || '';
  if (tag === 'Performance') {
    judge(window, 'DRAWS tile', tileValue(m, 'DRAWS'), gt.draws, 0.02, 0.002);
    judge(window, 'SHADOW-MAP DRAWS tile', tileValue(m, 'SHADOW-MAP DRAWS'), gt.shadowDraws, 0.02, 0.002);
    judge(window, 'DISPATCHES tile', tileValue(m, 'DISPATCHES'), gt.dispatches, 0.02, 0.002);
    judge(window, 'TRIANGLES tile', tileValue(m, 'TRIANGLES'), gt.triangles, 1, 0.002);
    judge(window, 'SHADOW TRIS tile', tileValue(m, 'SHADOW TRIS'), gt.shadowTriangles, 1, 0.002);
    judge(window, 'GPU bar', tileValue(m, 'GPU'), gt.gpuMs, 0.01, 0.01);
    judge(window, 'TEXTURES tile (device count unknown)', tileValue(m, 'TEXTURES'), null, 0, 0);
    judge(window, 'TEXTURE BYTES tile (device bytes unknown)', tileValue(m, 'TEXTURE BYTES'), null, 0, 0);
  }
  if (tag === 'Frame Graph') {
    judge(window, 'Frame Graph draws', textNumber(note, /draws, main and vegetation \(GPU call hooks, 1 s average\): ([^\n]+)/), gt.draws, 0.02, 0.002);
    judge(window, 'Frame Graph triangles', textNumber(note, /triangles, main and vegetation \(GPU call hooks, 1 s average\): ([^\n]+)/), gt.triangles, 1, 0.002);
    judge(window, 'Frame Graph shadow draws', textNumber(note, /shadow draws \(GPU call hooks, 1 s average\): ([^\n]+)/), gt.shadowDraws, 0.02, 0.002);
  }
  if (tag === 'Terrain') {
    const expected = gt.mainDrawnTriangles === null ? null : Math.round(gt.mainDrawnTriangles);
    judge(window, 'Terrain drawn triangles (main)', textNumber(note, /drawn triangles, main view \(atlas cull, sampled every 0\.5 s\): ([^\n]+)/), expected, 1, 0);
  }
  if (tag === 'GPU Passes') {
    const noteLines = note.split('\n');
    for (const label of Object.keys(gt.gc.render || {})) {
      const row = gt.gc.render[label];
      const line = noteLines.find((l) => l.startsWith(label + ': draws/frame '));
      const parsed = line ? /draws\/frame ([-\d.]+), indirect\/frame ([-\d.]+)/.exec(line) : null;
      if (!parsed) {
        record(window, 'GPU Passes row ' + label, null, (row.calls - row.indirect) / gt.f, 'FAIL');
        continue;
      }
      judge(window, 'GPU Passes draws/frame ' + label, Number(parsed[1]), (row.calls - row.indirect) / gt.f, 0.006, 0);
      judge(window, 'GPU Passes indirect/frame ' + label, Number(parsed[2]), row.indirect / gt.f, 0.006, 0);
    }
    for (const label of Object.keys(gt.gc.compute || {})) {
      const row = gt.gc.compute[label];
      const line = noteLines.find((l) => l.startsWith(label + ': dispatches/frame '));
      const parsed = line ? /dispatches\/frame ([-\d.]+)/.exec(line) : null;
      judge(window, 'GPU Passes dispatches/frame ' + label, parsed ? Number(parsed[1]) : null, row.calls / gt.f, 0.006, 0);
    }
  }
  if (tag === 'Physics') {
    record(window, 'Physics tab wording', null, null, /native-only/.test(note) ? 'FAIL' : 'pass');
  }
}

const unverified = [
  'SHOW tile: renderer present time, no independent ground truth in the logs',
  'FPS, MEMQ, MEMO, ENTITIES, SPRITES, MESHES, CPU total, SIM, LAUNCH, DRAW, frame interval: diagnostics and render-world timers',
  'Frame Graph section averages, render averages and the Update remainder: 60-frame timers',
  'Scene, Memory, Jobs, World, Parameters, Terrain resident counts: text only',
];

console.log('INSPECTOR-FIGURES ' + JSON.stringify({ records: records.length, windows, rows, unverified }));
if (records.length === 0) {
  console.log('INSPECTOR-FIGURES-RESULT FAIL: no INSPECTOR-TAB records');
  process.exit(1);
}
if (failures > 0) {
  console.log('INSPECTOR-FIGURES-RESULT FAIL (' + failures + ' failures)');
  process.exit(1);
}
if (unknowns > 0) {
  console.log('INSPECTOR-FIGURES-RESULT unknown (' + unknowns + ' figures had no ground truth)');
  process.exit(2);
}
console.log('INSPECTOR-FIGURES-RESULT PASS');
process.exit(0);
