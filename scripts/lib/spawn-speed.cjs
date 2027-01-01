'use strict';

const { createHash } = require('node:crypto');
const { execFileSync } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');
const { gzipSync } = require('node:zlib');
const { summarizeAllocations } = require('./allocations.cjs');
const { standInsOf } = require('./spawn-asked.cjs');
const { speedInPage, watchForWhole } = require('./spawn-speed-page.cjs');
const { alignSamples, quantile, readProfile, round, sumGarbage, sumGraphics, sumMainThread, sumPictures } = require('./spawn-speed-sums.cjs');
const { readNames } = require('./wasm-names.cjs');

const SETTLES_MS = 8000;
const PLAYS_MS = 20000;
const GRAPHICS_MS = 8000;
const PROFILED_MS = 12000;
const ALLOCATES_MS = 6000;
const TURNS_MS = 2500;
const EMPTY_MS = 6000;
const EMPTY_PAGE = 'speed-empty.html';
const SAMPLE_US = 250;
const HEAP_SAMPLE_BYTES = 8192;
const LEAST_COLOURS = 8;
const PACKED = /\.(m?js|json|css|html|wasm|wgsl|svg)$/;
const SPEED_ARGS = ['--enable-precise-memory-info'];
const FRAME_FILES = { 6: 'spawn6/draw/frame.mjs', 7: 'spawn/draw/frame.mjs' };
const VENDORS = { nvidia: '0x10de', amd: '0x1002' };
const MB = 1048576;
const NAME_CHARS = 90;

const pause = (ms) => new Promise((done) => setTimeout(done, ms));
const loadNow = () => Number(fs.readFileSync('/proc/loadavg', 'utf8').split(' ')[0]);
const readNumber = (file) => { try { return Number(fs.readFileSync(file, 'utf8')); } catch { return 0; } };

const cardOf = (gpu) => {
  const cards = '/sys/class/drm', name = fs.existsSync(cards) && fs.readdirSync(cards).find((one) => /^card\d+$/.test(one) && fs.existsSync(path.join(cards, one, 'device/vendor')) && fs.readFileSync(path.join(cards, one, 'device/vendor'), 'utf8').trim() === VENDORS[gpu]);
  return name ? path.join(cards, name, 'device') : null;
};
const askNvidia = (what) => { try { return execFileSync('nvidia-smi', ['--query-gpu=' + what, '--format=csv,noheader,nounits'], { encoding: 'utf8' }).trim().split('\n')[0].split(',').map(Number); } catch { return []; } };
function graphicsState(gpu) {
  if (gpu === 'nvidia') { const [busy = null, mhz = null] = askNvidia('utilization.gpu,clocks.sm'); return { busy, mhz }; }
  const device = cardOf(gpu);
  if (!device) return { busy: null, mhz: null };
  const steps = fs.existsSync(path.join(device, 'pp_dpm_sclk')) ? fs.readFileSync(path.join(device, 'pp_dpm_sclk'), 'utf8') : '';
  return { busy: readNumber(path.join(device, 'gpu_busy_percent')), mhz: Number(/(\d+)Mhz \*/i.exec(steps)?.[1]) || null };
}

function graphicsMemory(gpu) {
  if (gpu === 'nvidia') return askNvidia('memory.used')[0] ?? null;
  const device = cardOf(gpu);
  if (!device) return null;
  return (readNumber(path.join(device, 'mem_info_vram_used')) + readNumber(path.join(device, 'mem_info_gtt_used'))) / MB;
}

const sha = (file) => createHash('sha1').update(fs.readFileSync(file)).digest('hex');
function engineNames(root, asked) {
  const own = root && path.join(root, 'spawn/engine/spawn_bg.wasm');
  if (!own || !fs.existsSync(own)) return { names: null, said: 'the engine of this site is not here' };
  for (const file of [asked, path.join(__dirname, '../../web/spawn/engine/spawn.names')].filter(Boolean)) {
    const beside = path.join(path.dirname(file), 'spawn_bg.wasm');
    if (fs.existsSync(file) && fs.existsSync(beside) && sha(beside) === sha(own)) return { names: readNames(file), said: 'named by ' + path.basename(file) };
  }
  return { names: null, said: 'no names of this engine build are here: its functions are numbers' };
}

const shortName = (name) => {
  let short = name.replace(/\[[0-9a-f]{8,16}\]/g, '').replace(/::h[0-9a-f]{16}$/, ''), before = '';
  while (short.length > NAME_CHARS && short !== before) { before = short; short = short.replace(/<([^<>]{3,})>/g, (_, inner) => '{' + inner.split(' as ')[0].replace(/\w+::/g, '').slice(0, 24) + '}'); }
  return short.replace(/\{/g, '<').replace(/\}/g, '>').slice(0, 2 * NAME_CHARS);
};
const engineLabel = (names) => ({ functionName }) => {
  const [, one, other] = /^\$?func(\d+)$|^wasm-function\[(\d+)\]$/.exec(functionName) ?? [];
  return shortName((names && names.get(Number(one ?? other))) || functionName || '(anonymous)');
};

function countBytes(session, root) {
  const asked = new Map(), files = [];
  session.on('Network.responseReceived', ({ requestId, response }) => asked.set(requestId, response.fromDiskCache || response.fromServiceWorker ? null : response.url));
  session.on('Network.loadingFinished', ({ requestId, encodedDataLength }) => { const url = asked.get(requestId); if (url && /^https?:/.test(url)) files.push([url, encodedDataLength]); });
  return () => {
    const kinds = {};
    let raw = 0, packed = 0;
    for (const [url, bytes] of files) {
      const { pathname } = new URL(url), file = root && path.join(root, decodeURIComponent(pathname)), small = bytes > 0 && file && PACKED.test(pathname) && fs.existsSync(file) ? gzipSync(fs.readFileSync(file)).length : bytes, kind = path.extname(pathname) || 'page';
      raw += bytes;
      packed += small;
      kinds[kind] = round((kinds[kind] ?? 0) + small / 1e6, 3);
    }
    const said = { files: files.length, rawMb: round(raw / 1e6, 2), gzipMb: round(packed / 1e6, 2), mbByKind: kinds };
    files.length = 0;
    return said;
  };
}

const loadOf = () => {
  const { wasm, memory, wholeAt: wholeMs, firstAt: firstMs } = globalThis.__speed, last = wasm.find(([, , , isEngine]) => isEngine) ?? null;
  const file = performance.getEntriesByType('resource').find(({ name }) => /spawn_bg\.wasm/.test(name)), begun = last ? Math.min(...wasm.filter(([, , to]) => to <= last[2]).map(([, from]) => from)) : null;
  return { wholeMs, firstPictureMs: firstMs, wasmMs: last?.[2] ?? null, wasmFetchedMs: file?.responseEnd ?? null, wasmCompileMs: last ? last[2] - Math.max(begun, file?.responseEnd ?? begun) : null, afterWasmMs: last && wholeMs ? wholeMs - last[2] : null, wasmBytes: memory?.buffer.byteLength ?? null };
};
const rounded = (facts) => Object.fromEntries(Object.entries(facts).map(([name, value]) => [name, round(value, 0)]));

async function measureSpeed({ seat, address, more, look, root, gpu, game, generation, walks, ways, names: namesFile, out, withinMs }) {
  const began = Date.now(), host = { loadBefore: loadNow() }, memoryBefore = graphicsMemory(gpu), { names, said } = engineNames(root, namesFile);
  let bytes = null, session = null;
  await seat.open(address, [...more, ...SPEED_ARGS], { isPlain: true, before: async (page) => {
    await page.addInitScript(speedInPage);
    await page.addInitScript('(' + watchForWhole.toString() + ')(' + look.toString() + ', ' + JSON.stringify(seat.person) + ');');
    session = await page.context().newCDPSession(page);
    await session.send('Network.enable');
    bytes = countBytes(session, root);
  } });
  const { page } = seat;
  const whole = async () => { await page.waitForFunction(() => globalThis.__speed?.wholeAt > 0, null, { timeout: withinMs, polling: 200 }); return rounded(await page.evaluate(loadOf)); };
  const load = { ...await whole(), ...bytes() };
  await pause(SETTLES_MS);
  const later = bytes();
  await seat.reload();
  const warm = { ...await whole(), ...bytes() };
  await session.send('Network.disable');
  await pause(SETTLES_MS);
  const own = await seat.ask('net'), people = await seat.ask('people'), way = people[own.me] ? walks : 'none';
  const states = [];
  const play = async (ms) => {
    const until = Date.now() + ms;
    for (let turn = 0; Date.now() < until; turn += 1) {
      if (way !== 'none') await seat.go(ways[turn % ways.length], way);
      await pause(Math.min(TURNS_MS, Math.max(0, until - Date.now())));
      states.push(graphicsState(gpu));
      if (way !== 'none') await seat.let(way);
    }
  };
  const inWindow = async (ms, isDeep = false) => {
    await page.evaluate((deep) => globalThis.__speed.window(true, deep), isDeep);
    await play(ms);
    return page.evaluate(() => globalThis.__speed.window(false));
  };
  const stood = people[own.me];
  await play(TURNS_MS);
  const skipped = () => page.evaluate((file) => globalThis.__speed.skipped(file), FRAME_FILES[generation]).catch(() => null), skippedBefore = await skipped();
  states.length = 0;
  const seen = await inWindow(PLAYS_MS), skippedAfter = await skipped(), pictures = { ...sumPictures(seen), heldBackPerSecond: skippedBefore === null || skippedAfter === null ? null : round((skippedAfter - skippedBefore) / (seen.to - seen.from) * 1000) }, garbage = sumGarbage(seen);
  const middle = (what) => round(quantile(states.map((one) => one[what]).filter((n) => n !== null), 0.5), 0), cardBusyPercent = middle('busy'), cardMhz = middle('mhz');
  const held = await page.evaluate(() => ({ ...globalThis.__speed.held(), mapBytes: globalThis.__spawnDrawing?.().models?.mapBytes ?? null })), memoryAfter = graphicsMemory(gpu);
  await page.evaluate(() => { globalThis.__speed.want = globalThis.__speed.canvas; });
  await page.waitForFunction(() => globalThis.__speed.picture, null, { timeout: 60000 });
  const { colours } = await page.evaluate(() => globalThis.__speed.picture);

  await page.evaluate(() => globalThis.__speed.meter(true));
  await play(GRAPHICS_MS);
  await page.evaluate(() => globalThis.__speed.meter(false));
  await pause(500);
  const frames = await page.evaluate(() => globalThis.__speed.frames), programs = await page.evaluate((file) => globalThis.__speed.programNames(file), generation === '6' ? 'spawn6/draw/gpu.mjs' : 'spawn/draw/programs.mjs').catch(() => ({}));
  const graphics = { cardBusyPercent, cardMhz, ...sumGraphics(frames, programs), arePassesNamed: Object.keys(programs).length > 0, uploadedMbPerSecond: round(seen.uploaded / 1e6 / (seen.to - seen.from) * 1000, 2), uploadsPerPicture: round(seen.writes / Math.max(1, seen.presents.length)) };

  await session.send('Profiler.enable');
  await session.send('Profiler.setSamplingInterval', { interval: SAMPLE_US });
  await session.send('Profiler.start');
  const mark = await page.evaluate(() => globalThis.__speed.mark());
  const deep = await inWindow(PROFILED_MS, true);
  const { profile } = await session.send('Profiler.stop');
  const label = engineLabel(names), samples = alignSamples(readProfile(profile, label), mark), isOwn = new Map();
  const isGameFile = (file) => {
    if (!isOwn.has(file)) { const at = root && path.join(root, 'game/world', file); isOwn.set(file, !at || !fs.existsSync(at) || generation === '6' || /"game":\s*true/.test(fs.readFileSync(at, 'utf8').slice(-400))); }
    return isOwn.get(file);
  };
  const main = { ...sumMainThread(samples, deep, isGameFile), engineNames: said, pictures: sumPictures(deep, samples) };
  await session.send('Profiler.disable');

  await session.send('HeapProfiler.enable');
  await session.send('HeapProfiler.startSampling', { samplingInterval: HEAP_SAMPLE_BYTES, includeObjectsCollectedByMajorGC: true, includeObjectsCollectedByMinorGC: true });
  await play(ALLOCATES_MS);
  const allocated = summarizeAllocations((await session.send('HeapProfiler.stopSampling')).profile, (frame) => label(frame) + (frame.url ? ' ' + frame.url.replace(/^.*\/(?=(game|spawn6?|shell|vendor)\/)/, '') + ':' + (frame.lineNumber + 1) : ''), ALLOCATES_MS / 1000);
  const stands = (await seat.ask('people'))[own.me] ?? null;
  await session.send('HeapProfiler.disable');
  await session.send('Profiler.enable');
  await session.send('Profiler.setSamplingInterval', { interval: 2 * SAMPLE_US });
  await session.send('Profiler.start');
  await seat.reload();
  const profiled = await whole();
  const loadMark = await page.evaluate(() => globalThis.__speed.mark()), after = await inWindow(SETTLES_MS), { profile: loadProfile } = await session.send('Profiler.stop');
  const loadSamples = alignSamples(readProfile(loadProfile, label), loadMark);
  const partOfLoad = (seenThen) => { const { seconds, busyMsPerSecond, parts, top } = sumMainThread(loadSamples, seenThen, isGameFile); return { seconds, busyMsPerSecond, parts, top }; };
  warm.main = partOfLoad({ from: 0, to: profiled.wholeMs, turns: [] });
  warm.after = { ...partOfLoad(after), pictures: sumPictures(after, loadSamples) };
  await session.send('Profiler.disable');

  const emptyAt = new URL(EMPTY_PAGE, address).href;
  await page.route(emptyAt, (route) => route.fulfill({ contentType: 'text/html', body: fs.readFileSync(path.join(__dirname, '../../web/present-floor.html')) }));
  await page.goto(emptyAt);
  await pause(TURNS_MS);
  await page.evaluate(() => globalThis.__speed.window(true));
  await pause(EMPTY_MS);
  const { p50, p99, worst, perSecond } = sumPictures(await page.evaluate(() => globalThis.__speed.window(false)));
  host.emptyPage = { p50, p99, worst, perSecond };
  host.loadAfter = loadNow();

  const speed = {
    game, generation, gpu, at: new Date().toISOString(), tookSeconds: round((Date.now() - began) / 1000, 0), walks: way, standIns: standInsOf(root).length, host, load, laterMb: later.gzipMb, warm, pictures, main, graphics,
    garbage: { ...garbage, sampledKbPerSecond: allocated.kbPerSecond, sites: allocated.bySite },
    memory: { heapMb: round(held.heapBytes / MB), wasmMb: round(held.wasmBytes / MB), textures: held.textures, textureMb: round(held.textureBytes / MB), buffers: held.buffers, bufferMb: round(held.bufferBytes / MB), modelMapMb: held.mapBytes === null ? null : round(held.mapBytes / MB), programs: held.programs, gpuMb: memoryBefore === null || memoryAfter === null ? null : round(memoryAfter - memoryBefore, 0) },
    picture: { colours, isFull: colours >= LEAST_COLOURS }, stood, stands,
  };
  fs.writeFileSync(path.join(out, 'speed.json'), JSON.stringify(speed, null, 1));
  fs.writeFileSync(path.join(out, 'speed.cpuprofile'), JSON.stringify(profile));
  fs.writeFileSync(path.join(out, 'speed-load.cpuprofile'), JSON.stringify(loadProfile));
  return speed;
}

module.exports = { graphicsMemory, measureSpeed };
