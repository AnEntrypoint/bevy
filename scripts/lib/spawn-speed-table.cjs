'use strict';

const os = require('node:os');

const QUIET_LOAD = os.cpus().length / 2;
const COLUMNS = [
  ['first picture ms', ({ load }) => load.wholeMs],
  ['MB before it', ({ load }) => load.gzipMb],
  ['wasm ready ms', ({ load }) => load.wasmMs],
  ['warm ms', ({ warm }) => warm.wholeMs],
  ['pictures a second', ({ pictures }) => pictures.perSecond],
  ['empty page a second', ({ host }) => host.emptyPage?.perSecond],
  ['held back a second', ({ pictures }) => pictures.heldBackPerSecond],
  ['p50 ms', ({ pictures }) => pictures.p50],
  ['p99 ms', ({ pictures }) => pictures.p99],
  ['worst ms', ({ pictures }) => pictures.worst],
  ['over 33', ({ pictures }) => pictures.over33],
  ['over 50', ({ pictures }) => pictures.over50],
  ['main ms/s', ({ main }) => main.busyMsPerSecond],
  ['tick p50 ms', ({ main }) => main.tick.p50],
  ['tick p99 ms', ({ main }) => main.tick.p99],
  ['GPU ms', ({ graphics }) => graphics.msPerFrame],
  ['GPU busy %', ({ graphics }) => graphics.cardBusyPercent],
  ['GPU MHz', ({ graphics }) => graphics.cardMhz],
  ['draws', ({ graphics }) => graphics.draws],
  ['triangles', ({ graphics }) => graphics.triangles],
  ['garbage KB/s', ({ garbage }) => garbage.sampledKbPerSecond ?? garbage.kbPerSecond],
  ['JS heap MB', ({ memory }) => memory.heapMb],
  ['wasm MB', ({ memory }) => memory.wasmMb],
  ['textures MB', ({ memory }) => memory.textureMb],
  ['model maps MB', ({ memory }) => memory.modelMapMb],
  ['buffers MB', ({ memory }) => memory.bufferMb],
  ['GPU MB', ({ memory }) => memory.gpuMb],
];
const isNoisy = (speed) => Math.max(speed.host.loadBefore, speed.host.loadAfter) > QUIET_LOAD;
const lackingIn = ({ standIns }) => (standIns > 0 ? standIns + ' stand-ins, too low' : '');
const show = (value) => (value === null || value === undefined ? 'not known' : String(value));

function comparison(speed, base) {
  if (!base) return 'no earlier run';
  if (base.gpu !== speed.gpu) throw new Error(speed.game + ': the earlier run was drawn by ' + base.gpu + ' and this one by ' + speed.gpu + '; figures of two graphics cards are not compared');
  if (base.standIns !== undefined && speed.standIns !== undefined && base.standIns !== speed.standIns) return 'not compared: the earlier run had ' + base.standIns + ' stand-ins and this one ' + speed.standIns;
  if (isNoisy(base) || isNoisy(speed)) return 'not compared: ' + [isNoisy(base) && 'the earlier run', isNoisy(speed) && 'this run'].filter(Boolean).join(' and ') + ' had a busy host';
  return '';
}

const speedLine = (speed) => {
  const { load, warm, pictures, main, graphics, garbage, memory, host } = speed;
  return 'SPEED ' + [speed.game + ' on ' + speed.gpu, 'first picture ' + show(load.wholeMs) + ' ms', show(load.gzipMb) + ' MB', 'warm ' + show(warm.wholeMs) + ' ms', 'pictures ' + show(pictures.p50) + '/' + show(pictures.p99) + '/' + show(pictures.worst) + ' ms', pictures.over33 + ' over 33 and ' + pictures.over50 + ' over 50', 'main ' + show(main.busyMsPerSecond) + ' ms/s', 'tick ' + show(main.tick.p50) + '/' + show(main.tick.p99) + ' ms', 'GPU ' + show(graphics.msPerFrame) + ' ms', show(graphics.draws) + ' draws', 'garbage ' + show(garbage.sampledKbPerSecond ?? garbage.kbPerSecond) + ' KB/s', 'GPU memory ' + show(memory.gpuMb) + ' MB', 'load ' + host.loadBefore + ' to ' + host.loadAfter + (isNoisy(speed) ? ' NOISY' : ''), ...(lackingIn(speed) ? ['WITH ' + lackingIn(speed).toUpperCase()] : [])].join(', ');
};

function speedDocument(runs, bases = new Map()) {
  const partNames = new Map();
  for (const { main } of runs) for (const [part, ms] of Object.entries(main.parts)) { const name = part.replace(/^draw\/.*$/, 'draw js').replace(/^builtin\/.*$/, 'builtin js'); partNames.set(name, (partNames.get(name) ?? 0) + ms); }
  const names = [...partNames].sort((a, b) => b[1] - a[1]).map(([name]) => name), sumOf = (parts, name) => Object.entries(parts).reduce((sum, [part, ms]) => sum + (part.replace(/^draw\/.*$/, 'draw js').replace(/^builtin\/.*$/, 'builtin js') === name ? ms : 0), 0);
  const row = (cells) => '| ' + cells.join(' | ') + ' |', rule = (count) => '|' + '---|'.repeat(count);
  const notes = new Map(runs.map((speed) => [speed.game, comparison(speed, bases.get(speed.game))]));
  const cell = (speed, read) => { const now = show(read(speed)), base = bases.get(speed.game); return base && notes.get(speed.game) === '' ? show(read(base)) + ' → ' + now : now; };
  return ['# What converted games cost', '', 'Written by ' + '\x60node scripts/spawn-room-runs.cjs\x60' + '; do not edit it by hand. One page alone, its player walking. Before and after are shown as "before → after", only for runs on the same graphics card and a quiet host (load at most ' + QUIET_LOAD + ').' + (runs.some(lackingIn) ? ' A game with stand-ins was converted without its own pictures or models: what they would draw is missing, so its figures are too low.' : ''), '',
    row(['Game', 'GPU', 'Host load', ...COLUMNS.map(([name]) => name), 'Compared']), rule(COLUMNS.length + 4),
    ...runs.map((speed) => row([speed.game + (lackingIn(speed) ? ' (' + lackingIn(speed) + ')' : ''), speed.gpu, speed.host.loadBefore + ' to ' + speed.host.loadAfter + (isNoisy(speed) ? ' (noisy)' : ''), ...COLUMNS.map(([, read]) => cell(speed, read)), notes.get(speed.game) || 'yes'])), '',
    '## Main thread, ms per second', '', row(['Game', ...names]), rule(names.length + 1), ...runs.map((speed) => row([speed.game, ...names.map((name) => cell(speed, ({ main }) => +sumOf(main.parts, name).toFixed(1)))])), '',
    '## Pictures later than 50 ms, by cause', '', row(['Game', 'While playing', 'While profiled']), rule(3), ...runs.map((speed) => { const said = (causes) => Object.entries(causes).map(([cause, count]) => count + ' ' + cause).join(', ') || 'none'; return row([speed.game, said(speed.pictures.causes), said(speed.main.pictures.causes)]); }), ''].join('\n');
}

module.exports = { QUIET_LOAD, isNoisy, speedDocument, speedLine };
