'use strict';

const LONG_MS = 50;
const SLOW_MS = 33.4;
const TOP = 25;
const UPLOAD_BYTES = 4e6;
const COLLECTED_BYTES = 1e6;
const PROGRAM_MS = 4;
const MOST_HITCHES = 40;
const GAP_MS = 1.5;

const round = (value, digits = 1) => (typeof value === 'number' && Number.isFinite(value) ? +value.toFixed(digits) : null);
const quantile = (values, share) => {
  if (values.length === 0) return null;
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.min(sorted.length - 1, Math.floor(share * sorted.length))];
};

const PARTS = [
  [/\/game\/worker\//, () => 'game'],
  [/\/game\/world\/(.*)$/, () => 'game'],
  [/\/game\//, () => 'game'],
  [/\/spawn\/lib\/physics\/|\/spawn6\/physics\//, () => 'physics js'],
  [/\/spawn6?\/draw\/(.*)$/, ([, file], generation) => 'draw/' + generation + file],
  [/\/spawn\/net\/|\/spawn6\/net\/|\/vendor\//, () => 'net'],
  [/\/spawn\/device\/|\/spawn6\/page\/|\/shell\//, () => 'page'],
  [/\/spawn6\/builtin\/(.*)$/, ([, file]) => 'builtin/' + file],
  [/\/spawn\/core\/|\/spawn6\//, () => 'core'],
];
const pathOf = (url) => { try { return new URL(url).pathname; } catch { return url; } };
const partOf = (url) => {
  const path = pathOf(url);
  for (const [holds, name] of PARTS) { const match = holds.exec(path); if (match) return name(match, /\/spawn6\//.test(path) ? '6 ' : ''); }
  return null;
};
const isEngine = (url) => /\/spawn\/engine\//.test(url) || /^wasm:/.test(url);
const enginePart = (name) => (/^(physics|avian|yard|rig|ragdoll)_/.test(name) ? 'physics wasm' : /^draw_/.test(name) ? 'draw wasm' : /^memory_/.test(name) ? 'core wasm' : null);
const fileOf = (url) => pathOf(url).replace(/^.*\/(?=(game|spawn6?|shell|vendor)\/)/, '').replace(/^game\/world\//, '');

function readProfile(profile, label) {
  const nodes = new Map(profile.nodes.map((node) => [node.id, node])), parent = new Map(), known = new Map();
  for (const node of profile.nodes) for (const child of node.children ?? []) parent.set(child, node.id);
  const factsOf = (id) => {
    if (known.has(id)) return known.get(id);
    const stack = [];
    for (let at = id; at !== undefined; at = parent.get(at)) stack.push(nodes.get(at).callFrame);
    const [leaf] = stack, name = label(leaf);
    let part = null, file = null, module = null, isWasm = false;
    if (leaf.functionName === '(idle)') part = 'idle';
    else if (leaf.functionName === '(garbage collector)') part = 'gc';
    else if (leaf.functionName === '(program)' || leaf.functionName === '(root)') part = 'browser';
    else for (const frame of stack) {
      if (!frame.url) continue;
      if (isEngine(frame.url)) { isWasm = true; module ??= /spawn_bg|\/spawn\/engine\//.test(frame.url) || !/^wasm:/.test(frame.url) ? enginePart(label(frame)) : 'unpack wasm'; continue; }
      const own = partOf(frame.url);
      if (!own) continue;
      file = fileOf(frame.url);
      part = module ?? (isWasm ? 'other wasm' : own);
      break;
    }
    part ??= module ?? (isWasm ? 'other wasm' : 'browser');
    const own = stack.find(({ url }) => url && !isEngine(url)), where = leaf.url && !isEngine(leaf.url) ? ' ' + fileOf(leaf.url) + ':' + (leaf.lineNumber + 1) : own ? ' < ' + (own.functionName || 'a function') + ' ' + fileOf(own.url) + ':' + (own.lineNumber + 1) : '';
    const facts = { part, file, name: name + where, isTick: stack.some(({ functionName, url }) => (functionName === 'tick' && /\/spawn\/core\/start\.mjs$/.test(pathOf(url))) || (functionName === 'step' && /\/spawn6\/world\/\w+\.mjs$/.test(pathOf(url)))), isMark: stack.some(({ functionName }) => functionName === 'speedMarkSpin') };
    known.set(id, facts);
    return facts;
  };
  const samples = [];
  let at = profile.startTime;
  profile.samples.forEach((id, index) => { at += profile.timeDeltas[index]; samples.push({ at: at / 1000, ms: (profile.timeDeltas[index + 1] ?? 0) / 1000, ...factsOf(id) }); });
  return samples;
}

function alignSamples(samples, mark) {
  const first = samples.find(({ isMark }) => isMark);
  if (!first) throw new Error('the profile does not hold its mark');
  const offset = first.at - mark;
  return samples.map((sample) => ({ ...sample, at: sample.at - offset }));
}

const addTo = (sums, key, ms) => sums.set(key, (sums.get(key) ?? 0) + ms);
const sortedPerSecond = (sums, seconds, most = Infinity) => Object.fromEntries([...sums].sort((a, b) => b[1] - a[1]).slice(0, most).map(([key, ms]) => [key, round(ms / seconds, 2)]));

function sumMainThread(samples, { from, to, turns }, isGameFile) {
  const parts = new Map(), files = new Map(), names = new Map(), seconds = (to - from) / 1000, runs = [];
  let run = null;
  for (const sample of samples) {
    if (sample.at < from || sample.at >= to || sample.isMark) continue;
    const { ms, name, file } = sample, part = sample.part === 'game' ? (isGameFile(file) ? 'game' : 'library') : sample.part;
    addTo(parts, part, ms);
    if (part === 'game' || part === 'library') addTo(files, part + ' ' + file, ms);
    if (sample.part !== 'idle') addTo(names, name, ms);
    if (sample.isTick) {
      if (run && sample.at - run.to < GAP_MS) run.to = sample.at + ms; else runs.push(run = { from: sample.at, to: sample.at + ms });
    }
  }
  const idle = parts.get('idle') ?? 0;
  parts.delete('idle');
  const moved = turns.map(([, , clock]) => clock).filter((clock) => clock > 1e-6), tick = moved.length ? Math.min(...moved) : null, each = [];
  for (const [start, long, clock] of turns) {
    if (!(clock > 1e-6)) continue;
    const spent = runs.reduce((sum, one) => sum + Math.max(0, Math.min(one.to, start + long) - Math.max(one.from, start)), 0), count = Math.max(1, Math.round(clock / tick));
    for (let n = 0; n < count; n += 1) each.push(spent / count);
  }
  const all = [...parts.values()].reduce((sum, ms) => sum + ms, 0);
  return { seconds: round(seconds), busyMsPerSecond: round(all / seconds), idleMsPerSecond: round(idle / seconds), parts: sortedPerSecond(parts, seconds), gameFiles: sortedPerSecond(files, seconds, TOP), top: Object.entries(sortedPerSecond(names, seconds, TOP)), tick: { count: each.length, seconds: round(tick, 4), p50: round(quantile(each, 0.5), 2), p99: round(quantile(each, 0.99), 2) } };
}

const intervalsOf = ({ from, to, presents }) => presents.filter((at) => at >= from && at <= to).slice(1).map((at, index) => ({ from: presents[index], to: at, ms: at - presents[index] }));
const overlap = (entries, one) => entries.filter(([at, ms]) => at < one.to && at + ms > one.from);

function causeOf(one, seen, samples) {
  const programs = overlap(seen.programs, one), turns = overlap(seen.turns, one), tasks = overlap(seen.tasks ?? [], one), inTurns = turns.reduce((sum, [at, ms]) => sum + Math.min(at + ms, one.to) - Math.max(at, one.from), 0);
  const programMs = programs.reduce((sum, [, ms]) => sum + ms, 0), index = seen.turns.findIndex((turn) => turn === turns[0]), before = seen.turns[index - 1], last = turns.at(-1);
  const uploaded = last && before ? last[4] - before[4] : 0, collected = turns.reduce((most, turn, k) => Math.max(most, k > 0 ? turns[k - 1][3] - turn[3] : before ? before[3] - turn[3] : 0), 0);
  const longest = tasks.reduce((most, [, ms]) => Math.max(most, ms), 0);
  const its = { ms: round(one.ms), at: round((one.from - seen.from) / 1000, 2), rafMs: round(inTurns), longTaskMs: round(longest), programs: programs.filter(([, , name]) => name !== 'words').length, programMs: round(programMs), uploadMb: round(uploaded / 1e6, 2) };
  if (samples) {
    const within = samples.filter(({ at }) => at >= one.from && at < one.to), busy = within.filter(({ part }) => part !== 'idle'), names = new Map(), busyMs = busy.reduce((sum, { ms }) => sum + ms, 0), gc = busy.filter(({ part }) => part === 'gc').reduce((sum, { ms }) => sum + ms, 0);
    for (const { name, ms } of busy) addTo(names, name, ms);
    const top = [...names].sort((a, b) => b[1] - a[1]).slice(0, 4).map(([name, ms]) => [name, round(ms)]);
    Object.assign(its, { busyMs: round(busyMs), gcMs: round(gc), top });
    if (gc > one.ms * 0.25) return { ...its, cause: 'garbage collection' };
    if (busyMs < one.ms * 0.4) return { ...its, cause: programs.length ? 'a program made' : uploaded > UPLOAD_BYTES ? 'upload' : 'off the main thread' };
  }
  if (programMs > PROGRAM_MS || (programs.length > 0 && longest < LONG_MS)) return { ...its, cause: 'a program made' };
  if (uploaded > UPLOAD_BYTES) return { ...its, cause: 'upload' };
  if (samples || longest >= LONG_MS || inTurns > one.ms * 0.6) return { ...its, cause: !samples && collected > COLLECTED_BYTES && inTurns < one.ms * 0.3 ? 'garbage collection' : 'main thread' };
  return { ...its, cause: 'off the main thread' };
}

function sumPictures(seen, samples = null) {
  const intervals = intervalsOf(seen), ms = intervals.map((one) => one.ms), slow = intervals.filter((one) => one.ms > LONG_MS), turns = seen.turns.map(([, spent]) => spent);
  const hitches = slow.sort((a, b) => b.ms - a.ms).slice(0, MOST_HITCHES).map((one) => causeOf(one, seen, samples)), causes = {};
  for (const { cause } of hitches) causes[cause] = (causes[cause] ?? 0) + 1;
  return { seconds: round((seen.to - seen.from) / 1000), pictures: ms.length + 1, perSecond: round((ms.length + 1) / (seen.to - seen.from) * 1000), p50: round(quantile(ms, 0.5)), p99: round(quantile(ms, 0.99)), worst: round(ms.reduce((most, one) => Math.max(most, one), 0)), over33: ms.filter((one) => one > SLOW_MS).length, over50: slow.length, rafPerSecond: round(turns.length / (seen.to - seen.from) * 1000), rafP50: round(quantile(turns, 0.5), 2), rafP99: round(quantile(turns, 0.99), 2), causes, hitches };
}

function sumGraphics(frames, names) {
  const whole = frames.filter(({ passes }) => passes.length > 0), timed = whole.filter(({ isTimed }) => isTimed), rows = new Map(), count = whole.length;
  if (count === 0) return { frames: 0, timedFrames: 0 };
  for (const { isTimed, passes } of whole) for (const one of passes) {
    const [hash] = Object.entries(one.programs).sort((a, b) => b[1][1] - a[1][1] || b[1][0] - a[1][0])[0] ?? [], by = hash ? names[hash] ?? null : null;
    const key = one.kind + (one.target ? ' ' + one.target : '') + (by ? ': ' + by : ''), row = rows.get(key) ?? { passes: 0, ms: 0, draws: 0, indirect: 0, triangles: 0, instances: 0, dispatches: 0 };
    rows.set(key, row);
    row.passes += 1;
    if (isTimed) row.ms += one.ms ?? 0;
    for (const what of ['draws', 'indirect', 'triangles', 'instances', 'dispatches']) row[what] += one[what];
  }
  const passes = [...rows].map(([name, row]) => ({ name, ...Object.fromEntries(Object.entries(row).map(([what, sum]) => [what, what === 'ms' ? (timed.length ? round(sum / timed.length, 3) : null) : round(sum / count, 1)])) })).sort((a, b) => (b.ms ?? 0) - (a.ms ?? 0) || b.triangles - a.triangles);
  const total = (what) => round(passes.reduce((sum, row) => sum + (row[what] ?? 0), 0), what === 'ms' ? 2 : 0);
  const lags = whole.map(({ lagMs }) => lagMs).filter((ms) => typeof ms === 'number');
  return { frames: count, timedFrames: timed.length, spanMs: round(quantile(timed.map(({ spanMs }) => spanMs).filter((ms) => typeof ms === 'number'), 0.5), 2), lagP50: round(quantile(lags, 0.5)), lagP99: round(quantile(lags, 0.99)), msPerFrame: timed.length ? total('ms') : null, passesPerFrame: total('passes'), draws: total('draws'), indirectDraws: total('indirect'), triangles: total('triangles'), instances: total('instances'), dispatches: total('dispatches'), byPass: passes };
}

const sumGarbage = ({ from, to, turns }) => {
  let grown = 0, collections = 0;
  for (let k = 1; k < turns.length; k += 1) { const by = turns[k][3] - turns[k - 1][3]; if (by > 0) grown += by; else if (by < -COLLECTED_BYTES) collections += 1; }
  return { kbPerSecond: round(grown / 1024 / ((to - from) / 1000)), collections };
};

module.exports = { alignSamples, partOf, quantile, readProfile, round, sumGarbage, sumGraphics, sumMainThread, sumPictures };
