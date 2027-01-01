'use strict';

const OVER_MS = 34;
const BUSY_SHARE = 0.5;
const UPLOAD_BYTES = 2 << 20;
const SLOW_MEDIAN_MS = 28;
const NEAR = 60;
const PIPELINE_BEFORE_MS = 100;

const NAMED = [
  [/^createShaderModule$|^create(Render|Compute)Pipeline(Async)?$/, 'shader work on the main thread'],
  [/^writeTexture$|^copyExternalImageToTexture$|^createImageBitmap$|^decodeAudioData$/, 'asset decode or upload'],
  [/^mapAsync$|^getMappedRange$/, 'GPU readback'],
];
const SPECIFIC = [
  [/\/spawn\/draw\/(link|once|one-site|rewriter|rewrite-worker|wgsl|prelude|programs|mend|short|unmixed|writer)\.mjs|\/spawn\/core\/wgsl\.mjs/, 'shader work on the main thread'],
  [/\/spawn\/draw\/(textures|models|unpack|unpacker|unpacking|squeeze|text)\.mjs|\/spawn\/device\/(store|sound|vector|tally|lasting|parcel)\.mjs/, 'asset decode or upload'],
  [/\/spawn6\/draw\/(materials|pictures|models)\.mjs/, 'asset decode or upload'],
  [/\/spawn\/draw\/meshes\.mjs|\/spawn6\/draw\/(meshes|shapes)\.mjs|\/(mesh|meshes|geometry|voxels?)(\/[^/]*)?\.m?js$/, 'mesh build'],
  [/\/physics\/|collid|\/physics[^/]*\.m?js$/, 'physics or collider build'],
];
const GENERAL = [
  [/\/game\//, 'game scripts'],
  [/\/spawn6?\/net\/|\/shell\/|\/vendor\//, 'network'],
  [/\/spawn6?\/draw\//, 'draw frame encoding'],
  [/\/spawn\/core\/|\/spawn\/lib\/|\/spawn6\/(world|builtin)\//, 'engine step'],
  [/\/spawn\/device\/|\/spawn6\/page\//, 'page and shell'],
  [/\/spawn\/engine\/|^wasm:/, 'engine wasm'],
];

const firstOf = (rules, text) => rules.find(([pattern]) => pattern.test(text))?.[1];

function categoryOf(stack) {
  const leaf = stack[0]?.name ?? '';
  if (leaf === '(idle)') return 'idle';
  if (leaf === '(garbage collector)') return 'garbage collection';
  for (const frame of stack) {
    const found = firstOf(NAMED, frame.name) ?? firstOf(SPECIFIC, frame.url);
    if (found) return found;
  }
  for (const frame of stack) {
    const found = firstOf(GENERAL, frame.url);
    if (found) return found;
  }
  return leaf === '(program)' ? 'browser' : 'other script';
}

const short = (url) => url.replace(/^https?:\/\/[^/]+\//, '').replace(/[?#].*$/, '').slice(-60);

function samplesOf(profile, offsetMs) {
  const nodes = new Map(profile.nodes.map((node) => [node.id, node])), parents = new Map();
  for (const node of profile.nodes) for (const child of node.children ?? []) parents.set(child, node.id);
  const known = new Map();
  const read = (id) => {
    let found = known.get(id);
    if (found) return found;
    const stack = [];
    for (let at = id; at !== undefined; at = parents.get(at)) {
      const { functionName, url, lineNumber } = nodes.get(at).callFrame;
      if (functionName !== '(root)') stack.push({ name: functionName || '(anonymous)', url, line: lineNumber + 1 });
    }
    found = { category: categoryOf(stack), label: stack[0] ? stack[0].name + ' ' + short(stack[0].url) + ':' + stack[0].line : '(root)' };
    known.set(id, found);
    return found;
  };
  const out = [];
  let time = profile.startTime;
  profile.samples.forEach((id, i) => {
    time += profile.timeDeltas[i];
    out.push({ at: time / 1000 - offsetMs, ms: (profile.timeDeltas[i + 1] ?? 1000) / 1000, ...read(id) });
  });
  return out;
}

function markedAt(profile) {
  const marked = new Set(profile.nodes.filter((node) => node.callFrame.functionName === 'hitchMarkSpin').map((node) => node.id));
  let time = profile.startTime;
  for (let i = 0; i < profile.samples.length; i++) {
    time += profile.timeDeltas[i];
    if (marked.has(profile.samples[i])) return time / 1000;
  }
  return null;
}

const median = (list) => [...list].sort((a, b) => a - b)[list.length >> 1];
const ranked = (totals, most) => [...totals].sort((a, b) => b[1] - a[1]).slice(0, most).map(([name, ms]) => [name, Math.round(ms * 10) / 10]);

function lowerBound(samples, at) {
  let low = 0, high = samples.length;
  while (low < high) { const mid = (low + high) >> 1; if (samples[mid].at < at) low = mid + 1; else high = mid; }
  return low;
}

function causeOf({ from, to, samples, gpu, localMedian }) {
  const ms = to - from, categories = new Map(), leaves = new Map();
  let busy = 0;
  for (let i = lowerBound(samples, from); i < samples.length && samples[i].at < to; i++) {
    const one = samples[i];
    if (one.category === 'idle') continue;
    busy += one.ms;
    categories.set(one.category, (categories.get(one.category) ?? 0) + one.ms);
    leaves.set(one.label, (leaves.get(one.label) ?? 0) + one.ms);
  }
  const during = gpu.filter((one) => one.at < to && (one.end || Infinity) > from - (one.kind === 'pipeline' || one.kind === 'shader' ? PIPELINE_BEFORE_MS : ms));
  const count = (kind) => during.filter((one) => one.kind === kind).length;
  const bytes = during.reduce((sum, one) => sum + (one.kind === 'upload' && one.at >= from - ms ? one.bytes : 0), 0);
  const top = ranked(categories, 4);
  let cause;
  if (busy >= BUSY_SHARE * ms && top.length) cause = top[0][0];
  else if (count('pipeline') + count('shader')) cause = 'main thread idle while pipelines build';
  else if (bytes > UPLOAD_BYTES || count('decode')) cause = 'asset decode or upload';
  else if (localMedian > SLOW_MEDIAN_MS) cause = 'sustained GPU load';
  else cause = 'off the main thread, unnamed (GPU or host)';
  return { cause, isMainThread: busy >= BUSY_SHARE * ms, busyMs: Math.round(busy), categories: top, functions: ranked(leaves, 6), pipelines: count('pipeline'), shaders: count('shader'), uploadMB: Math.round(bytes / 104857.6) / 10, decodes: count('decode'), readbacks: count('readback') };
}

function hitchesOf({ presents, rafs, gpu, samples, phase }) {
  const beats = presents.length > 2 ? presents : rafs, spans = beats.slice(1).map((at, i) => at - beats[i]), found = [];
  spans.forEach((ms, i) => {
    if (ms <= OVER_MS) return;
    const localMedian = median(spans.slice(Math.max(0, i - NEAR), i + NEAR + 1));
    const from = beats[i], to = beats[i + 1];
    found.push({ phase, at: Math.round(from), ms: Math.round(ms * 10) / 10, localMedianMs: Math.round(localMedian * 10) / 10, isSustained: localMedian > OVER_MS, ...causeOf({ from, to, samples, gpu, localMedian }) });
  });
  return { found, frames: spans.length, meanMs: Math.round((spans.reduce((sum, ms) => sum + ms, 0) / Math.max(1, spans.length)) * 10) / 10 };
}

function tableOf(hitches) {
  const rows = new Map();
  for (const one of hitches) {
    const row = rows.get(one.cause) ?? { cause: one.cause, count: 0, sustained: 0, over100: 0, worstMs: 0, overMs: 0 };
    row.count += 1;
    row.sustained += one.isSustained ? 1 : 0;
    row.over100 += one.ms > 100 ? 1 : 0;
    row.worstMs = Math.max(row.worstMs, one.ms);
    row.overMs += one.ms - OVER_MS;
    rows.set(one.cause, row);
  }
  return [...rows.values()].map((row) => ({ ...row, overMs: Math.round(row.overMs) })).sort((a, b) => b.overMs - a.overMs);
}

module.exports = { OVER_MS, categoryOf, causeOf, hitchesOf, markedAt, samplesOf, tableOf };
